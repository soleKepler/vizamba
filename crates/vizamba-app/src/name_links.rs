//! Names that link to their pages, marks and row actions.

use super::*;

impl App {
    pub(super) fn gate<'a>(el: impl Into<Element<'a, Message>>, enabled: bool) -> Element<'a, Message> {
        let el = el.into();
        if enabled { el } else { mouse_area(el).interaction(mouse::Interaction::NotAllowed).into() }
    }

    /// Without the page (whose header has the Edit Mode button), the next panel's header offers it.
    pub(super) fn edit_layout_button(&self) -> Element<'_, Message> {
        tip(
            icon_button(ph::PENCIL_SIMPLE, icon_size::S).style(ghost_button(self.header_ink(), pal().text_primary)).on_press(Message::ToggleEdit),
            i18n::tr("Edit Mode"),
        )
    }

    /// The name of the album `id`, for its menu: the words of a link to it may be a song's title (the bar's) or cut short.
    fn album_words(&self, id: &str, words: &str) -> String {
        self.library.as_ref().and_then(|l| l.album(id)).map_or_else(|| words.to_string(), |a| a.name.clone())
    }

    /// Text that is a link: plain at rest, accent under the pointer. Cut off at its width.
    pub(super) fn text_link<'a>(&self, words: String, size_px: f32, bold: bool, colour: Color, msg: Message) -> Element<'a, Message> {
        self.text_link_over(words, size_px, bold.then(body_bold), colour, self.accent, msg)
    }

    /// `text_link` that turns `over` under the pointer.
    pub(super) fn text_link_over<'a>(&self, words: String, size_px: f32, font: Option<iced::Font>, colour: Color, over: Color, msg: Message) -> Element<'a, Message> {
        let words_for_menu = words.clone();
        let t = text(words).size(size_px).wrapping(iced::widget::text::Wrapping::None);
        let t = if let Some(font) = font { t.font(font) } else { t };
        let entries: Option<Vec<MenuItem>> = match &msg {
            Message::ShowArtist(id, _) if id.is_empty() => Some(vec![MenuItem::new(Group::GoTo, ph::MICROPHONE_STAGE, i18n::tr("Go to the artist"), msg.clone())]),
            Message::ShowArtist(id, name) => {
                let on = self.avoided.artist(id);
                let item = avoid::Item { kind: avoid::Kind::Artist, id: id.clone(), name: name.clone() };
                let mut v = vec![MenuItem::new(Group::GoTo, ph::MICROPHONE_STAGE, i18n::tr("Go to the artist"), msg.clone())];
                if self.can_radio() {
                    v.insert(0, discover_view::radio_item(discover_view::RadioFrom { kind: vizamba_core::discover::Seed::Artist, id: id.clone(), name: name.clone(), seed: Vec::new() }));
                }
                if self.can_suggest() {
                    v.insert(0, MenuItem::new(Group::Library, ph::SHARE_NETWORK, i18n::tr("Suggest to someone"), Message::OpenSuggest(SuggestItem::Artist(id.clone(), name.clone()))).server_only());
                }
                v.push(MenuItem::new(Group::Avoid, ph::PROHIBIT, if on { i18n::tr("Stop avoiding this artist") } else { i18n::tr("Avoid this artist") }, Message::ToggleAvoid(item)).on(on));
                Some(menu::for_song(v, vizamba_storage::is_local(id)))
            }
            Message::OpenAlbumPage(id) => {
                let on = self.avoided.has(avoid::Kind::Album, id);
                let words_for_menu = self.album_words(id, &words_for_menu);
                let item = avoid::Item { kind: avoid::Kind::Album, id: id.clone(), name: words_for_menu.clone() };
                let mut v = vec![MenuItem::new(Group::GoTo, ph::VINYL_RECORD, i18n::tr("Go to the album"), msg.clone())];
                if self.can_radio() {
                    // The album's first song opens the queue, so the radio starts from something that is in the album.
                    let seed = self.library.as_ref().and_then(|l| l.album_detail(id)).and_then(|d| d.songs.into_iter().next()).into_iter().collect();
                    v.insert(0, discover_view::radio_item(discover_view::RadioFrom { kind: vizamba_core::discover::Seed::Album, id: id.clone(), name: words_for_menu.clone(), seed }));
                }
                if self.server.is_some() {
                    v.push(discover_view::share_item(discover_view::ShareOf::Album(id.clone(), words_for_menu.clone())));
                }
                if self.can_suggest() {
                    v.insert(0, MenuItem::new(Group::Library, ph::SHARE_NETWORK, i18n::tr("Suggest to someone"), Message::OpenSuggest(SuggestItem::Album(id.clone(), words_for_menu.clone()))).server_only());
                }
                v.push(MenuItem::new(Group::Avoid, ph::PROHIBIT, if on { i18n::tr("Stop avoiding this album") } else { i18n::tr("Avoid this album") }, Message::ToggleAvoid(item)).on(on));
                Some(menu::for_song(v, vizamba_storage::is_local(id)))
            }
            _ => None,
        };
        let hint = match &msg {
            Message::ShowArtist(..) | Message::ShowUser(_) => Some(i18n::trf("Open {}", &[words_for_menu.clone()])),
            Message::OpenAlbumPage(id) => Some(i18n::trf("Open {}", &[self.album_words(id, &words_for_menu)])),
            _ => None,
        };
        let link = clip::clip(button(t).padding(0.0).link().style(bare_button(colour, over)).on_press(msg));
        let link: Element<'a, Message> = match hint {
            Some(h) => tip(link, &h),
            None => link.into(),
        };
        match entries {
            Some(entries) => mouse_area(link).on_right_press(Message::LinkMenu(entries)).into(),
            None => link,
        }
    }

    /// The song that plays, as a key for what arrives with a new one (its names).
    pub(super) fn song_key(&self) -> u64 {
        let entry = self.queue.current();
        match entry.and_then(|e| self.queue.meta(e)).and_then(|m| m.id.as_ref()) {
            Some(id) => motion::key(id),
            None => motion::key(entry),
        }
    }

    /// The names of the song that plays, rising into place with a new one (no veil: what is behind them moves).
    pub(super) fn arriving_names<'a>(&self, names: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
        motion::appear(self.song_key(), Color::TRANSPARENT, names).settled().into()
    }

    /// A glyph that fades in when it changes: play and pause, repeat all and one. Switching on or off with the same glyph
    /// (the star, shuffle) is the button's own colour fade.
    pub(super) fn turning_icon<'a>(glyph: char, px: f32) -> motion::appear::Appear<'a, Message> {
        motion::appear(motion::key(glyph), Color::TRANSPARENT, icon(glyph, px)).ink().settled().length(motion::HOVER).rise(0.0)
    }

    pub(super) fn current_album_link(&self) -> Option<Message> {
        self.queue
            .current()
            .and_then(|id| self.queue.meta(id))
            .and_then(|m| m.id.clone())
            .and_then(|sid| self.library.as_ref().and_then(|l| l.song(&sid)).and_then(|s| s.album_id.clone()))
            .map(Message::OpenAlbumPage)
    }

    /// What the pause between songs says in `room`: "Next song in 3 s" (or that it is held), only the time when the words do not
    /// fit, and the whole of it for a tooltip.
    pub(super) fn wait_words(&self, left: u32, room: f32, size_px: f32) -> (String, String) {
        let time = if left >= 60 { format!("{}:{:02}", left / 60, left % 60) } else { format!("{left} s") };
        // The same song again (Repeat One, or a queue of one on Repeat All) is a repeat, not a next song.
        let again = self.queue.current().is_some() && self.queue.peek_next(true) == self.queue.current();
        let words = match (again, self.paused) {
            (false, false) => "Next song in {}",
            (false, true) => "Paused · next song in {}",
            (true, false) => "Repeats in {}",
            (true, true) => "Paused · repeats in {}",
        };
        let whole = i18n::trf(words, std::slice::from_ref(&time));
        let fits = whole.chars().map(em_of).sum::<f32>() * size_px <= room;
        (if fits { whole.clone() } else { time }, whole)
    }

    pub(super) fn current_artist_el(&self, words: String, size_px: f32, room: f32) -> Element<'_, Message> {
        self.current_artist_in(words, size_px, room, (self.on_bar(pal().text_secondary), self.accent, self.on_bar(self.accent)))
    }

    /// The artist of the song that plays in a colour, the one the links turn under the pointer, and the countdown's.
    pub(super) fn current_artist_in(&self, words: String, size_px: f32, room: f32, (rest, over, running): (Color, Color, Color)) -> Element<'_, Message> {
        // During the pause between songs the artist's line counts down to the next one (accent while it runs, grey while held).
        if let Some(left) = self.waiting {
            let (shown, whole) = self.wait_words(left, room, size_px);
            let cut = shown != whole;
            let line: Element<'_, Message> = text(shown).size(size_px).color(if self.paused { rest } else { running }).wrapping(iced::widget::text::Wrapping::None).into();
            return if cut { tip(line, &whole) } else { line };
        }
        let credits = self.current_credits();
        if credits.is_empty() {
            return text(words).size(size_px).color(rest).wrapping(iced::widget::text::Wrapping::None).into();
        }
        // Each name is still a link; what does not fit is cut with "…", whole on hover.
        self.artist_links_in(&credits, size_px, Some(room), rest, over)
    }

    pub(super) fn maybe_link(&self, words: String, size_px: f32, bold: bool, colour: Color, to: Option<Message>) -> Element<'_, Message> {
        match to {
            Some(msg) => self.text_link(words, size_px, bold, colour, msg),
            None => {
                let t = text(words).size(size_px).color(colour).wrapping(iced::widget::text::Wrapping::None);
                if bold { t.font(body_bold()).into() } else { t.into() }
            }
        }
    }

    pub(super) fn credits_for(&self, display: Option<&str>, primary_id: Option<&str>, listed: &[ArtistRef]) -> Vec<artists::Credit> {
        let Some(lib) = &self.library else { return artists::credits(display, primary_id, listed, &|_| None, &|_| None) };
        let key = Arc::as_ptr(lib) as usize;
        let mut cache = self.artist_maps.borrow_mut();
        if cache.as_ref().is_none_or(|c| c.0 != key) {
            let names: HashMap<String, String> = lib.artists.iter().map(|a| (a.id.clone(), a.name.clone())).collect();
            let ids: HashMap<String, String> = lib.artists.iter().map(|a| (artists::simple(&a.name), a.id.clone())).collect();
            *cache = Some((key, names, ids));
        }
        let Some((_, names, ids)) = cache.as_ref() else { return Vec::new() };
        artists::credits(display, primary_id, listed, &|id| names.get(id).cloned(), &|n| ids.get(&artists::simple(n)).cloned())
    }

    pub(super) fn song_credits(&self, s: &Song) -> Vec<artists::Credit> {
        self.credits_for(s.artist.as_deref(), s.artist_id.as_deref(), &s.artists)
    }

    pub(super) fn album_credits(&self, a: &Album) -> Vec<artists::Credit> {
        self.credits_for(a.artist.as_deref(), a.artist_id.as_deref(), &a.artists)
    }

    pub(super) fn current_credits(&self) -> Vec<artists::Credit> {
        let Some(meta) = self.queue.current().and_then(|id| self.queue.meta(id)) else { return Vec::new() };
        match meta.id.as_deref().and_then(|sid| self.library.as_ref().and_then(|l| l.song(sid))) {
            Some(song) => self.song_credits(song),
            None => self.credits_for(meta.artist.as_deref(), None, &[]),
        }
    }

    /// The artist line of a queue row: each artist is a link to their page when the song is one of the
    /// library's; otherwise (a local file) it is the plain text, cut to the room there is.
    /// The artist's line of a queue row in `colour`; on the playing row's box (`boxed`) the links take it too.
    pub(super) fn queue_artist_el(&self, i: usize, history: bool, artist: &str, room: f32, (colour, boxed): (Color, bool)) -> Element<'_, Message> {
        let id = if history { self.home_data.recent.get(i).map(|s| s.id.as_str()) } else { self.queue.id_at(i).and_then(|id| self.queue.meta(id)).and_then(|m| m.id.as_deref()) };
        if !id.is_some_and(|id| self.labelled(id)) {
            return self.queue_artist_words(i, history, artist, room, (colour, boxed));
        }
        // Where the tag would leave the artist hardly a word, the folder icon stands in.
        let narrow = room - self.local_mark_w(false) < space::XXL;
        if artist.is_empty() {
            return self.local_mark(narrow);
        }
        let room = (room - self.local_mark_w(narrow)).max(0.0);
        row![self.queue_artist_words(i, history, artist, room, (colour, boxed)), self.local_mark(narrow)].spacing(space::XS).align_y(Alignment::Center).into()
    }

    fn queue_artist_words(&self, i: usize, history: bool, artist: &str, room: f32, (colour, boxed): (Color, bool)) -> Element<'_, Message> {
        let library_song = |sid: &str| self.library.as_ref().and_then(|l| l.song(sid));
        let credits = if history {
            self.home_data.recent.get(i).map(|s| self.song_credits(s)).unwrap_or_default()
        } else {
            match self.queue.id_at(i).and_then(|id| self.queue.meta(id)) {
                Some(m) => match m.id.as_deref().and_then(library_song) {
                    Some(song) => self.song_credits(song),
                    None => m.id.as_ref().map_or_else(Vec::new, |_| self.credits_for(m.artist.as_deref(), None, &[])),
                },
                None => Vec::new(),
            }
        };
        if credits.is_empty() {
            let shown = fit(artist, room, ty::CAPTION);
            return cut_tip(artist, &shown, text(shown.clone()).size(ty::CAPTION).color(colour).wrapping(iced::widget::text::Wrapping::None));
        }
        clip::clip(if boxed { self.artist_links_on(&credits, ty::CAPTION, room, colour) } else { self.artist_line(credits, room) }).into()
    }

    pub(super) fn artist_links(&self, credits: &[artists::Credit], size_px: f32, room: Option<f32>) -> Element<'_, Message> {
        self.artist_links_in(credits, size_px, room, pal().text_secondary, self.accent)
    }

    /// Artist links on a name box, in its ink: the accent would not read there.
    pub(super) fn artist_links_on(&self, credits: &[artists::Credit], size_px: f32, room: f32, ink: Color) -> Element<'_, Message> {
        self.artist_links_in(credits, size_px, Some(room), ink, ink)
    }

    /// `artist_links` in a colour of their own (on the player bar's fill), and the one they turn under the pointer.
    fn artist_links_in(&self, credits: &[artists::Credit], size_px: f32, room: Option<f32>, colour: Color, over: Color) -> Element<'_, Message> {
        if credits.is_empty() {
            return Space::new().into();
        }
        let full = artists::join(credits);
        let mut parts: Vec<(String, &artists::Credit)> = Vec::new();
        match room {
            None => parts.extend(credits.iter().map(|c| (c.name.clone(), c))),
            Some(room) => {
                let mut used = String::new();
                for (i, c) in credits.iter().enumerate() {
                    let candidate = if i == 0 { c.name.clone() } else { format!("{used}, {}", c.name) };
                    let fitted = fit(&candidate, room, size_px);
                    if fitted == candidate {
                        parts.push((c.name.clone(), c));
                        used = candidate;
                        continue;
                    }
                    let tail: String = fitted.chars().skip(used.chars().count() + if i == 0 { 0 } else { 2 }).collect();
                    if tail.chars().count() > 1 {
                        parts.push((tail, c));
                    }
                    break;
                }
            }
        }
        let mut line = row![].align_y(Alignment::Center);
        let mut shown = String::new();
        for (i, (words, credit)) in parts.iter().enumerate() {
            if i > 0 {
                line = line.push(text(", ").size(size_px).color(colour).wrapping(iced::widget::text::Wrapping::None));
                shown.push_str(", ");
            }
            shown.push_str(words);
            line = line.push(self.text_link_over(words.clone(), size_px, None, colour, over, Message::ShowArtist(credit.id.clone().unwrap_or_default(), credit.name.clone())));
        }
        if room.is_some() {
            cut_tip(&full, &shown, clip::clip(line))
        } else {
            line.into()
        }
    }

    pub(super) fn song_album_link(&self, s: &Song, size: f32, room: f32) -> Element<'_, Message> {
        // Its share of the card, cut with "…" so it never runs into the time.
        let full = s.album.clone().unwrap_or_default();
        let shown = fit(&full, room.max(space::XXL), size);
        let link: Element<'_, Message> = match &s.album_id {
            Some(id) if !full.is_empty() => self.text_link(shown.clone(), size, false, pal().text_secondary, Message::OpenAlbumPage(id.clone())),
            _ => text(shown.clone()).size(size).color(pal().text_secondary).wrapping(iced::widget::text::Wrapping::None).into(),
        };
        cut_tip(&full, &shown, clip::clip(link))
    }

    /// Does this song, album, artist or playlist carry the LOCAL label?
    pub(super) fn labelled(&self, id: &str) -> bool {
        settings::shows_local_label(self.local_label, self.has_server(), vizamba_storage::is_local(id))
    }

    /// What the label takes of a row's room, the gap before it included.
    pub(super) fn local_mark_w(&self, narrow: bool) -> f32 {
        space::XS + if narrow { icon_size::XS } else { i18n::tr("LOCAL").chars().map(em_of).sum::<f32>() * ty::CAPTION + 2.0 * space::XS }
    }

    /// The LOCAL label of a row: the tag, or on a narrow row the folder icon in its place.
    pub(super) fn local_mark<'a>(&self, narrow: bool) -> Element<'a, Message> {
        let mark: Element<'a, Message> = if narrow { icon(ph::FOLDER_OPEN, icon_size::XS).color(pal().text_secondary).into() } else { word_tag(i18n::tr("LOCAL").to_string(), 0.0).into() };
        tip(mark, i18n::tr("On this computer"))
    }

    /// A cover with the label in its top right corner when `id` carries it.
    pub(super) fn marked_cover<'a>(&self, picture: Element<'a, Message>, side: f32, id: &str) -> Element<'a, Message> {
        if !self.labelled(id) {
            return picture;
        }
        cornered(picture, tip(word_tag(i18n::tr("LOCAL").to_string(), space::XXS), i18n::tr("On this computer")), side)
    }

    pub(super) fn marked_name<'a>(&self, name: &str, id: &str, room: f32, colour: Option<Color>) -> Element<'a, Message> {
        let mut words = text(name_words(name, room, self.tag_room(id), name_width)).size(ty::BODY).wrapping(iced::widget::text::Wrapping::None);
        if let Some(colour) = colour {
            words = words.color(colour);
        }
        if !self.labelled(id) {
            return container(clip::clip(words)).width(Length::Fill).into();
        }
        row![words, self.local_mark(self.compact_page())].spacing(space::XS).align_y(Alignment::Center).width(Length::Fill).into()
    }

    /// What the label takes of the room of the name it follows.
    pub(super) fn tag_room(&self, id: &str) -> f32 {
        if self.labelled(id) { self.local_mark_w(self.compact_page()) } else { 0.0 }
    }

    /// The artist line of a song's row, with the label right after the names inside the same `room`.
    pub(super) fn song_line(&self, id: &str, credits: Vec<artists::Credit>, room: f32, narrow: bool) -> Element<'_, Message> {
        if !self.labelled(id) {
            return self.artist_line(credits, room);
        }
        if credits.is_empty() {
            return self.local_mark(narrow);
        }
        let room = (room - self.local_mark_w(narrow)).max(0.0);
        row![self.artist_line(credits, room), self.local_mark(narrow)].spacing(space::XS).align_y(Alignment::Center).into()
    }

    pub(super) fn artist_line(&self, credits: Vec<artists::Credit>, room: f32) -> Element<'_, Message> {
        self.artist_links(&credits, ty::CAPTION, Some(room))
    }

    /// An action in a section's header row: one step stronger than a row's actions, like the
    /// carousel arrows beside it.
    pub(super) fn header_action(&self, glyph: char, label: &str, msg: Option<Message>) -> Element<'_, Message> {
        self.title_action(glyph, false, label, msg)
    }

    pub(super) fn title_action(&self, glyph: char, on: bool, label: &str, msg: Option<Message>) -> Element<'_, Message> {
        self.ghost_action(glyph, if on { self.accent } else { pal().text_secondary }, label, msg)
    }

    pub(super) fn item_action(&self, glyph: char, on: bool, label: &str, msg: Option<Message>) -> Element<'_, Message> {
        self.ghost_action(glyph, if on { self.accent } else { pal().text_muted }, label, msg)
    }

    pub(super) fn ghost_action(&self, glyph: char, rest: Color, label: &str, msg: Option<Message>) -> Element<'_, Message> {
        tip(icon_button(glyph, icon_size::S).style(ghost_button(rest, pal().text_primary)).on_press_maybe(msg), label)
    }

    pub(super) fn box_action(&self, glyph: char, on: bool, label: &str, msg: Option<Message>, inks: namebox::Inks) -> Element<'_, Message> {
        tip(icon_button(glyph, icon_size::M).style(box_button(inks.words, on)).on_press_maybe(msg), label)
    }

    /// Play on a name box: the largest icon there, always the last.
    pub(super) fn box_play(&self, label: &str, msg: Option<Message>, inks: namebox::Inks) -> Element<'_, Message> {
        tip(icon_button(ph::PLAY, icon_size::L).style(box_button(inks.words, false)).on_press_maybe(msg), label)
    }

    /// One of the buttons that show on a tile's cover while the pointer is on the tile.
    pub(super) fn cover_action(&self, glyph: char, on: bool, label: &str, msg: Option<Message>) -> Element<'_, Message> {
        tip(icon_button(glyph, icon_size::S).style(cover_button(self.accent, on)).on_press_maybe(msg), label)
    }

    /// `tile` (a cover `side` wide with its names under it) with `actions` along the cover's foot while the pointer is on it.
    pub(super) fn with_cover_actions<'a>(&self, tile: impl Into<Element<'a, Message>>, side: f32, actions: Vec<Element<'a, Message>>) -> Element<'a, Message> {
        let fade = tile_fade(side, cover_radius(side), self.screen_scale * self.scale());
        let mut line = row![].spacing(space::XS).align_y(Alignment::Center);
        for action in actions.into_iter().take(cover_actions_that_fit(side)) {
            line = line.push(action);
        }
        let foot = container(line)
            .width(Length::Fixed(side))
            .height(Length::Fixed(fade.high))
            .align_x(Alignment::End)
            .align_y(iced::alignment::Vertical::Bottom)
            .padding(iced::Padding { top: 0.0, right: space::XXS, bottom: space::XS, left: space::XXS });
        crate::motion::reveal::reveal_on_hover(tile, side, fade, foot)
    }

    /// `item_action` for one a row shows while the pointer is on it: its icon fades in as it comes. One that shows because
    /// it is on is there at once when the row is new.
    pub(super) fn row_action(&self, glyph: char, on: bool, label: &str, msg: Option<Message>) -> Element<'_, Message> {
        self.row_action_in(glyph, on, if on { self.accent } else { pal().text_muted }, label, msg)
    }

    /// `row_action` resting in `colour`.
    pub(super) fn row_action_in(&self, glyph: char, on: bool, colour: Color, label: &str, msg: Option<Message>) -> Element<'_, Message> {
        let coming = motion::appear(motion::key(glyph), Color::TRANSPARENT, icon(glyph, icon_size::S)).ink().length(motion::HOVER).rise(0.0);
        tip(
            icon_button_of(if on { coming.settled() } else { coming })
                .style(ghost_button(colour, pal().text_primary))
                .on_press_maybe(msg),
            label,
        )
    }

    /// The same button about the playing song, in the player bar: it sits on the bar's colour, so at rest it is one step
    /// brighter than a row's.
    pub(super) fn bar_action(&self, glyph: char, on: bool, label: &str, msg: Option<Message>) -> Element<'_, Message> {
        tip(
            icon_button_of(Self::turning_icon(glyph, icon_size::S))
                .style(self.bar_look(ghost_button(if on { self.accent } else { pal().text_secondary }, pal().text_primary)))
                .on_press_maybe(msg),
            label,
        )
    }
}
