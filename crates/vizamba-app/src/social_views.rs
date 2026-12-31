//! The Party widget, suggestions, notifications and emoji.

use iced::widget::column;

use super::*;

/// `words` on at most two lines of `width`, broken at a space where there is one; the second ends in "…" when the rest
/// does not fit. The text is drawn unwrapped, so a row knows how high it is.
fn two_lines(words: &str, width: f32, size: f32) -> String {
    let first = fit(words, width, size);
    if first == words {
        return first;
    }
    let held = first.trim_end_matches('…');
    let end = if words[held.len()..].starts_with(' ') { held.len() } else { held.rfind(' ').unwrap_or(held.len()) };
    format!("{}\n{}", words[..end].trim_end(), fit(words[end..].trim_start(), width, size))
}

/// Said in the bell while music plays: short enough that the warning survives two lines.
const READY_PLAYING: &str = "Vizamba {} is ready. Restarting stops the music.";

/// The width a bell row has for its words and buttons.
fn note_words_width() -> f32 {
    size::PARTY_CARD_W - 2.0 * space::M - size::AVATAR_CHAT - space::S - size::SCROLL_GUTTER - stroke::SCROLLBAR
}

/// The words an emoji is found by in the picker's search: its name as far as there is one.
fn emoji_name(emoji: &str) -> &'static str {
    emoji::GROUPS.iter().flat_map(|g| g.emoji).find(|(e, _)| *e == emoji).map_or("", |(_, words)| words)
}

impl App {
    /// What does not fit in the player bar, in a small menu: the same buttons, doing the same.
    /// Settings > Online: the people you blocked on the activity service, each with a button to unblock.
    pub(super) fn blocked_list(&self) -> Option<Element<'_, Message>> {
        if self.activity_blocked.is_empty() {
            return None;
        }
        // What the UNBLOCK button takes beside a name, about.
        let button_w = i18n::tr("UNBLOCK").chars().map(em_of).sum::<f32>() * ty::CAPTION + 2.0 * space::M;
        let rows = self
            .activity_blocked
            .iter()
            .map(|name| box_cell(row![container(self.settings_name(name, button_w + 2.0 * space::M, ty::BODY)).width(Length::Fill), text_button(i18n::tr("UNBLOCK"), self.accent, false).on_press(Message::BlockUser(name.clone(), false))].align_y(Alignment::Center)))
            .collect();
        Some(self.settings_group(i18n::tr("Blocked people"), rows))
    }

    pub(super) fn party_widget(&self) -> Element<'_, Message> {
        let widget_w = self.panel_inner(Item::Chat).map_or_else(|| self.layout.panel_w(Item::Chat), |r| r.width);
        let title_room = (widget_w - space::L - space::M - size::TARGET - space::XS - self.shrink_room(Item::Chat)).max(space::XXL);
        let header = self.widget_header(
            Item::Chat,
            row![
                label(&fit(i18n::tr("Party"), title_room / size::LABEL_TRACKING, ty::CAPTION)),
                Space::new().width(Length::Fill),
                self.party_perms_button().unwrap_or_else(|| Space::new().into()),
            ]
            .spacing(space::XS)
            .align_y(Alignment::Center),
        );
        let mut out = column![header].spacing(space::S);
        // A short widget gives its room to the list: the party shrinks to one row of small squares, and, shorter still, to the invitations only.
        let room = self.panel_inner(Item::Chat).map_or(f32::MAX, |r| r.height);
        let form = party_views::PartyForm::of(room);
        if let Some(party) = self.party_section(form, widget_w) {
            out = out.push(party);
        } else if self.activity_client.is_none() {
            // Said here, or nothing would tell that parties exist.
            let line = if self.server.is_none() { i18n::tr("Connect to a server first") } else { i18n::tr("Set its address in Settings > Online.") };
            out = out.push(self.empty_compact(ph::USERS_THREE, i18n::tr("Parties need the activity service"), line, self.empty_way(i18n::tr("SET ITS ADDRESS"), Message::OpenActivitySettings)));
        }
        // What was suggested to you and who is listening scroll together, so neither squeezes the other out.
        let mut lists = column![].spacing(space::L);
        if let Some(suggested) = self.suggested_to_you(widget_w, if form == party_views::PartyForm::Full { size::SUGGESTED_SHOWN } else { 1 }) {
            lists = lists.push(suggested);
        }
        let lists = lists.push(self.party_users_view());
        out.push(themed_scroll(container(lists).padding(Padding { bottom: size::SCROLL_END_PAD, ..Padding::ZERO }), self.accent).height(Length::Fill)).into()
    }

    /// What other people suggested to you, the newest first (the service keeps it two days). A DJ's party members'
    /// suggestions are in the queue instead.
    fn suggested_to_you(&self, width: f32, most: usize) -> Option<Element<'_, Message>> {
        let me = self.server_user.as_str();
        let members: &[String] = self.party.as_ref().filter(|_| self.party_dj()).map_or(&[], |p| &p.members);
        let mut got: Vec<_> = self
            .chat
            .iter()
            .filter(|m| m.to.is_some() && !m.from.eq_ignore_ascii_case(me) && !members.contains(&m.from) && !party_engine::is_party_note(m))
            .filter_map(|m| m.song_id.as_deref().map(|id| (m, id)))
            .collect();
        got.sort_by_key(|(m, _)| std::cmp::Reverse(m.id));
        if got.is_empty() {
            return None;
        }
        let mut col = column![self.party_section_head(i18n::tr("Suggested to you").to_string(), None)].spacing(0.0);
        for (m, id) in got.into_iter().take(most) {
            let (title, song, open) = self.suggestion_of(id, &m.body);
            let by = m.from.clone();
            let cover = song.as_ref().and_then(|s| s.cover_art.clone());
            let buttons = match (song, suggestion_group(id)) {
                (Some(song), _) => vec![
                    self.item_action(ph::PLAY, true, i18n::tr("Play"), Some(Message::PlaySong(Box::new(song.clone())))),
                    self.item_action(ph::QUEUE, false, i18n::tr("Add to queue"), Some(Message::AddToQueue(Box::new(song)))),
                ],
                (None, Some((kind, rest))) => {
                    let mut b = vec![self.item_action(ph::PLAY, true, i18n::tr("Play"), Some(Message::GroupPlay(kind, rest.to_string(), title.clone(), false)))];
                    if kind.can_queue() {
                        b.push(self.item_action(ph::QUEUE, false, i18n::tr("Add to queue"), Some(Message::GroupQueue(kind, rest.to_string()))));
                    }
                    b
                }
                (None, None) => Vec::new(),
            };
            let row = self.party_row(cover, &title, by, buttons, width);
            col = col.push(match open {
                // An album, playlist or artist opens from its row.
                Some(open) => tip(mouse_area(row).on_press(open).interaction(iced::mouse::Interaction::Pointer), i18n::trf("Open “{}”", &[title.clone()]).as_str()),
                None => row,
            });
        }
        Some(col.into())
    }

    /// What a suggestion carries: its name, the song when it is one that this library has, and the message that
    /// opens it when it is an album, a playlist or an artist.
    pub(super) fn suggestion_of(&self, id: &str, body: &str) -> (String, Option<Song>, Option<Message>) {
        // The words after the emoji at the start of the body.
        let words = body.split_once(' ').map_or(body, |(_, rest)| rest).to_string();
        if let Some(album) = id.strip_prefix("album:") {
            return (words, None, Some(Message::OpenAlbumPage(album.to_string())));
        }
        if let Some(playlist) = id.strip_prefix("playlist:") {
            return (words, None, Some(Message::OpenPlaylistPage(playlist.to_string())));
        }
        if let Some(artist) = id.strip_prefix("artist:") {
            return (words.clone(), None, Some(Message::ShowArtist(artist.to_string(), words)));
        }
        // Not in the library copy (not synced yet): the server's own answer by its id, once it came.
        let song = self.library.as_ref().and_then(|l| l.song(id)).cloned().or_else(|| self.suggested_songs.get(id).cloned().flatten());
        let title = song.as_ref().map_or_else(|| words.split(" · ").next().unwrap_or("").to_string(), |s| s.title.clone());
        (title, song, None)
    }

    /// Ask the server for a suggested song the library copy does not have, by its id (once per song).
    pub(super) fn ask_suggested_song(&mut self, id: String) {
        // Once per song, whatever the answer; and not before the library copy is loaded (until then every song looks unknown).
        if self.library.is_none() || !self.suggested_asked.insert(id.clone()) {
            return;
        }
        let Some(client) = self.server.clone() else { return };
        self.spawn(async move {
            let answer = match client.song(&id).await {
                Ok(song) => Ok(Some(song)),
                // Subsonic's "data not found" (70), and an id the server cannot read at all (10: missing parameter).
                Err(vizamba_core::subsonic::Error::Api { code: 70, .. }) => Ok(None),
                Err(e) => Err(e.to_string()),
            };
            Message::SuggestedSong(id, answer)
        });
    }

    /// The sync started from a suggestion's notice ended: the notice says what came of it.
    pub(super) fn sync_for_suggestion_ended(&mut self, failed: Option<String>) {
        let Some(ask) = self.notice_sync.clone().filter(|s| s.running) else { return };
        let song = self.library.as_ref().and_then(|l| l.song(&ask.song_id)).cloned();
        let words = match (&failed, &song) {
            (Some(e), _) => i18n::trf("The library could not be synced: {}", &[e.clone()]),
            (None, Some(_)) => i18n::trf("Library synced. “{}” is in it now.", &[ask.title.clone()]),
            (None, None) => i18n::trf("Library synced, but “{}” isn't on your server.", &[ask.title.clone()]),
        };
        self.notify(words);
        self.notice_song = song.or_else(|| self.suggested_songs.get(&ask.song_id).cloned().flatten());
        self.notice_sync = Some(SyncAsk { running: false, done: true, ..ask });
    }

    /// Keep the bell's list in step with what is going on: a newer version, and invitations that wait. Only what needs
    /// an answer is listed, and it goes when it is answered; a reaction, a suggestion or a message is not.
    pub(super) fn sync_notes(&mut self) {
        let update = match &self.update {
            UpdateState::Available(r) | UpdateState::Downloading(r, ..) | UpdateState::Ready(r, _) | UpdateState::External(r) => Some(r.version.clone()),
            _ => None,
        };
        let all: Vec<NoteKind> = update.into_iter().map(NoteKind::Update).chain(self.party_invites.iter().map(|i| NoteKind::Invite(i.party_id))).collect();
        // A cleared notification stays cleared until what it is about is gone (a new version or invitation is a new one).
        self.notes_cleared.retain(|n| all.contains(n));
        let wanted: Vec<NoteKind> = all.into_iter().filter(|n| !self.notes_cleared.contains(n)).collect();
        let before = self.notes.len();
        self.notes.retain(|n| wanted.contains(n));
        let mut added = false;
        for w in wanted {
            if !self.notes.contains(&w) {
                self.notes.push(w);
                added = true;
            }
        }
        if self.notes.len() > NOTES_MAX {
            let extra = self.notes.len() - NOTES_MAX;
            self.notes.drain(..extra);
        }
        if added && !self.notes_open {
            self.notes_unread = true;
        }
        if self.notes.is_empty() && before > 0 {
            self.notes_unread = false;
        }
    }

    /// The bell in the title bar, with a dot while something new waits.
    pub(super) fn bell_button(&self) -> Element<'_, Message> {
        let bell = self.title_button(ph::BELL, i18n::tr("Notifications"), Message::ToggleNotes, pal().bg_hover, self.notes_open, false);
        let accent = self.accent;
        let dot: Element<'_, Message> = if self.notes_unread && !self.notes_open {
            container(Space::new().width(Length::Fixed(size::DOT)).height(Length::Fixed(size::DOT)))
                .style(move |_| container::Style { background: Some(Background::Color(accent)), border: iced::Border { radius: (size::DOT / 2.0).into(), ..Default::default() }, ..Default::default() })
                .into()
        } else {
            Space::new().into()
        };
        let dot = container(dot).width(Length::Fixed(size::TITLE_BAR_H)).height(Length::Fixed(size::TITLE_BAR_H)).align_x(iced::alignment::Horizontal::Right).align_y(iced::alignment::Vertical::Top).padding(space::S);
        stack![bell, dot].into()
    }

    /// The bell's list under the bell: the newest first, each with what can be done about it.
    pub(super) fn notes_view(&self) -> Element<'_, Message> {
        // A dialog (a link from a row asks first) is drawn under popovers: the list waits for it to be answered.
        if self.dialog.is_some() {
            return Space::new().into();
        }
        let mut list = column![].spacing(0.0);
        let mut row_heights = Vec::new();
        if self.notes.is_empty() {
            list = list.push(container(self.empty_compact(ph::BELL, i18n::tr("Nothing new."), i18n::tr("Updates and invitations show up here."), None)).height(Length::Fixed(size::NOTES_EMPTY_H)));
        }
        let avail = note_words_width();
        for (i, note) in self.notes.iter().rev().enumerate() {
            let (lead, words, buttons): (Element<'_, Message>, String, Element<'_, Message>) = match note {
                NoteKind::Update(version) => {
                    let (words, buttons): (String, Element<'_, Message>) = match &self.update {
                        UpdateState::Available(_) => (i18n::trf("Vizamba {} is available.", &[version.clone()]), self.update_button()),
                        UpdateState::Downloading(_, true, _) => (i18n::trf("Installing Vizamba {}…", &[version.clone()]), self.update_button()),
                        UpdateState::Downloading(..) => (i18n::trf("Downloading Vizamba {}…", &[version.clone()]), row![self.update_button(), self.cancel_update_button()].spacing(space::XS).into()),
                        UpdateState::Ready(..) => (i18n::trf(if self.music_plays() { READY_PLAYING } else { "Vizamba {} is ready to install." }, &[version.clone()]), self.update_button()),
                        _ => (i18n::trf("Version {} is available. This copy cannot update itself.", &[version.clone()]), text_button(i18n::tr("RELEASES PAGE"), self.accent, false).on_press(Message::OpenUrl(RELEASES_PAGE.to_string())).into()),
                    };
                    (container(icon(ph::ARROWS_CLOCKWISE, icon_size::M).color(pal().text_secondary)).center(Length::Fixed(size::AVATAR_CHAT)).into(), words, buttons)
                }
                NoteKind::Invite(id) => {
                    let from = self.party_invites.iter().find(|i| i.party_id == *id).map(|i| i.from.clone()).unwrap_or_default();
                    (
                        self.avatar_view(&from, size::AVATAR_CHAT),
                        i18n::trf("{} invited you to a party", &[from]),
                        row![(if i == 0 { primary_button(i18n::tr("ACCEPT"), self.accent) } else { text_button(i18n::tr("ACCEPT"), self.accent, false) }).on_press(Message::PartyAccept(*id)), quiet_button(i18n::tr("DECLINE"), self.accent).on_press(Message::PartyDecline(*id))].spacing(space::XS).into(),
                    )
                }
            };
            let shown = two_lines(&words, avail, ty::CAPTION);
            let row_h = size::NOTE_ROW_H + if shown.contains('\n') { space::M } else { 0.0 };
            row_heights.push(row_h);
            let said = cut_tip(&words, if shown.ends_with('…') { &shown } else { &words }, text(shown.clone()).size(ty::CAPTION).color(pal().text_primary).wrapping(iced::widget::text::Wrapping::None));
            let body = column![said, buttons].spacing(space::XXS);
            let line = row![container(lead).align_y(iced::alignment::Vertical::Top), body].spacing(space::S);
            if i > 0 {
                list = list.push(hairline_h());
            }
            list = list.push(container(line).padding([space::S, 0.0]).height(Length::Fixed(row_h)));
        }
        let shown_rows = row_heights.iter().take(size::NOTES_ROWS_SHOWN);
        let hairlines = shown_rows.len().saturating_sub(1) as f32 * stroke::HAIRLINE;
        let list_h = if self.notes.is_empty() { size::NOTES_EMPTY_H } else { shown_rows.sum::<f32>() + hairlines };
        let clear = tip(icon_box(ph::TRASH, icon_size::S, size::OPTIONS_HEADER_H).style(ghost_button(pal().text_secondary, pal().text_primary)).on_press_maybe((!self.notes.is_empty()).then_some(Message::ClearNotes)), i18n::tr("Clear all notifications"));
        let header = container(row![label(i18n::tr("Notifications")), Space::new().width(Length::Fill), clear].align_y(Alignment::Center)).height(Length::Fixed(size::OPTIONS_HEADER_H)).align_y(Alignment::Center);
        let card_h = 2.0 * space::M + size::OPTIONS_HEADER_H + space::S + list_h;
        let card = container(column![header, themed_scroll(list, self.accent).height(Length::Fixed(list_h))].spacing(space::S))
            .width(Length::Fixed(size::PARTY_CARD_W))
            .height(Length::Fixed(card_h))
            .padding(space::M)
            .style(|_| card_style());
        let card: Element<'_, Message> = mouse_area(self.appear_sized(card.into(), Length::Fixed(size::PARTY_CARD_W), Length::Fixed(card_h))).on_press(Message::Noop).on_right_press(Message::Noop).interaction(mouse::Interaction::Idle).into();
        // Right under the bell, which sits left of the party button and the four window buttons.
        let after = if self.dock_hides(Item::Chat) { 4.0 } else { 5.0 };
        let right = self.window.width - after * size::TITLE_BAR_H;
        let anchor = Rectangle::new(Point::new(right - size::TITLE_BAR_H, -self.chrome()), Size::new(size::TITLE_BAR_H, self.chrome()));
        self.popover(anchor, card, size::PARTY_CARD_W, card_h, Message::CloseNotes)
    }

    /// The song that plays now is a file of this device.
    pub(super) fn playing_local(&self) -> bool {
        self.queue.current().and_then(|id| self.queue.meta(id)).is_some_and(|m| m.server_id().is_none())
    }

    pub(super) fn window_title(&self) -> String {
        let song = self.queue.current().and_then(|id| {
            let track = self.queue.get(id)?;
            let meta = self.queue.meta(id);
            let title = meta.map(|m| m.title.clone()).or_else(|| track.path.file_stem().map(|s| s.to_string_lossy().into_owned()))?;
            Some((title, meta.and_then(|m| m.artist.clone())))
        });
        preview_title(song.as_ref().map(|(title, artist)| (title.as_str(), artist.as_deref())))
    }

    /// The song that plays now, as a library song (or from what the queue knows of it).
    pub(super) fn playing_song(&self) -> Option<Song> {
        let id = self.queue.current()?;
        let meta = self.queue.meta(id)?;
        let song_id = meta.server_id()?.to_string();
        self.library.as_ref().and_then(|l| l.song(&song_id)).cloned().or_else(|| {
            serde_json::from_value(serde_json::json!({"id": song_id, "title": meta.title, "artist": meta.artist, "album": meta.album})).ok()
        })
    }

    pub(super) fn suggest_song(&mut self, song: &Song, to: &str) {
        self.suggest_item(&SuggestItem::Song(Box::new(song.clone())), to);
    }

    /// Send `item` to `to` as a suggestion: a whisper that carries the song, album, playlist or artist.
    pub(super) fn suggest_item(&mut self, item: &SuggestItem, to: &str) {
        let (Some(service), Some(client)) = (self.activity_client.clone(), self.server.clone()) else {
            self.notify(i18n::tr("Suggestions need the activity service."));
            return;
        };
        let (id, body) = item.wire();
        let who = to.to_string();
        let auth = client.auth_for_service();
        self.chat_ms = 0;
        let done = i18n::trf("Suggested “{}” to {}.", &[item.name().to_string(), who.clone()]);
        self.spawn(async move { Message::ChatSent(service_call(service, auth, move |c| { let (b, w, i) = (body.clone(), who.clone(), id.clone()); Box::pin(async move { c.suggest(&b, &w, &i).await.map(|_| ()) }) }).await, Some(done)) });
    }

    /// Every emoji, in a grid, for a reaction to a song someone plays.
    pub(super) fn emoji_view(&self) -> Element<'_, Message> {
        let cols = size::EMOJI_COLS;
        let searching = !self.emoji_search.trim().is_empty();
        let shown: Vec<&'static str> = if searching { emoji::search(&self.emoji_search) } else { emoji::GROUPS[self.emoji_group.min(emoji::GROUPS.len() - 1)].emoji.iter().map(|(e, _)| *e).collect() };
        let mut grid = column![].spacing(space::XS);
        if shown.is_empty() {
            grid = grid.push(text(i18n::tr("No emoji found.")).size(ty::CAPTION).color(pal().text_secondary));
        }
        for chunk in shown.chunks(cols) {
            let mut line = row![].spacing(space::XS);
            for e in chunk {
                let b = tip(button(container(text(*e).size(ty::SUBTITLE).font(emoji_font()).shaping(iced::widget::text::Shaping::Advanced)).center(Length::Fill))
                    .width(Length::Fixed(size::TARGET))
                    .height(Length::Fixed(size::TARGET))
                    .padding(0.0)
                    .style(ghost_button(pal().text_primary, pal().text_primary))
                    .on_press(Message::EmojiPicked((*e).to_string())), emoji::shown(emoji_name(e)));
                line = line.push(b);
            }
            grid = grid.push(line);
        }
        // The groups, one tab each (the group's own emoji), and the search above them.
        let mut tabs = row![].spacing(space::XS);
        for (i, g) in emoji::GROUPS.iter().enumerate() {
            let on = !searching && i == self.emoji_group;
            let tab = button(container(text(g.tab).size(ty::SUBTITLE).font(emoji_font()).shaping(iced::widget::text::Shaping::Advanced)).center(Length::Fill))
                .width(Length::Fixed(size::TARGET))
                .height(Length::Fixed(size::TARGET))
                .padding(0.0)
                .style(outline_button(self.accent, on))
                .raised()
                .on_press(Message::EmojiGroup(i));
            tabs = tabs.push(tip(tab, i18n::tr(g.name)));
        }
        let search = search_field(i18n::tr("Search emoji"), &self.emoji_search, self.accent, Message::EmojiSearch).id(iced::widget::Id::new("emoji-search")).width(Length::Fill);
        let card_w = cols as f32 * size::TARGET + (cols - 1) as f32 * space::XS + 2.0 * space::M + size::SCROLL_GUTTER;
        let rows_shown = size::EMOJI_ROWS_SHOWN as f32;
        let list_h = rows_shown * size::TARGET + (rows_shown - 1.0) * space::XS;
        let card_h = size::FIELD_H + size::TARGET + list_h + 2.0 * space::XS + 2.0 * space::M;
        let card = container(column![search, tabs, themed_scroll(grid, self.accent).height(Length::Fixed(list_h))].spacing(space::XS))
            .padding(space::M)
            .width(Length::Fixed(card_w))
            .height(Length::Fixed(card_h))
            .style(|_| card_style());
        let card: Element<'_, Message> = mouse_area(self.appear_sized(card.into(), Length::Fixed(card_w), Length::Fixed(card_h))).on_press(Message::Noop).on_right_press(Message::Noop).interaction(mouse::Interaction::Idle).into();
        let anchor = match &self.emoji_pick {
            Some(EmojiTarget::Song(user, _)) => {
                let seen = self.react_anchors.borrow().get(user).copied().unwrap_or_else(|| Rectangle::new(self.emoji_at, Size::new(size::TARGET, size::TARGET)));
                let x = if i18n::is_rtl() { self.window.width - seen.x - seen.width } else { seen.x };
                Rectangle::new(Point::new(x, seen.y - self.chrome()), seen.size())
            }
            _ => Rectangle::new(self.emoji_at, Size::new(1.0, 1.0)),
        };
        self.popover(anchor, card, card_w, card_h, Message::CloseEmojiPick)
    }

    /// The reaction popover: four icons under the button of the row it was opened from.
    pub(super) fn react_view(&self, user: &str) -> Element<'_, Message> {
        let kinds = [
            (vizamba_core::activity::Reaction::Like, i18n::tr("Like")),
            (vizamba_core::activity::Reaction::Fire, i18n::tr("Fire")),
            (vizamba_core::activity::Reaction::Sad, i18n::tr("Sad")),
            (vizamba_core::activity::Reaction::Laugh, i18n::tr("Laugh")),
        ];
        let mut buttons = row![].spacing(space::XS);
        for (kind, words) in kinds {
            let emoji = button(container(text(reaction_emoji(kind)).size(ty::SUBTITLE).font(emoji_font()).shaping(iced::widget::text::Shaping::Advanced)).center(Length::Fill))
                .width(Length::Fixed(size::TARGET))
                .height(Length::Fixed(size::TARGET))
                .padding(0.0)
                .style(ghost_button(pal().text_primary, pal().text_primary))
                .on_press(Message::React(kind));
            buttons = buttons.push(tip(emoji, words));
        }
        // The three dots open every emoji, to send any one of them.
        if let Some((_, song_id)) = &self.react_menu {
            let more = icon_button(ph::DOTS_THREE, icon_size::S).style(ghost_button(pal().text_secondary, pal().text_primary)).on_press(Message::OpenEmojiPick(EmojiTarget::Song(user.to_string(), song_id.clone()), self.cursor));
            buttons = buttons.push(tip(more, i18n::tr("More emojis")));
        }
        let card_w = 5.0 * size::TARGET + 4.0 * space::XS + 2.0 * space::S;
        let card_h = size::TARGET + 2.0 * space::S;
        let card = self.appear_sized(container(buttons).padding(space::S).width(Length::Fixed(card_w)).style(|_| card_style()).into(), Length::Fixed(card_w), Length::Fixed(card_h));
        let card: Element<'_, Message> = mouse_area(card).on_press(Message::Noop).on_right_press(Message::Noop).interaction(mouse::Interaction::Idle).into();
        let seen = self.react_anchors.borrow().get(user).copied().unwrap_or_else(|| Rectangle::new(Point::new(self.window.width / 2.0, self.window.height / 2.0), Size::new(size::TARGET, size::TARGET)));
        let x = if i18n::is_rtl() { self.window.width - seen.x - seen.width } else { seen.x };
        let anchor = Rectangle::new(Point::new(x, seen.y - self.chrome()), seen.size());
        self.popover(anchor, card, card_w, card_h, Message::CloseReact)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bells_ready_row_keeps_the_restart_warning() {
        let said = |table: &str, key: &str| table.lines().filter_map(|l| l.split_once('\t')).find(|(k, _)| *k == key).map_or_else(|| key.to_string(), |(_, v)| v.to_string());
        for (language, table) in [("en", ""), ("tr", include_str!("i18n/tr.tsv")), ("es", include_str!("i18n/es.tsv"))] {
            let words = i18n::fill(&said(table, READY_PLAYING), &["0.100.0n.100".to_string()]);
            assert!(table.is_empty() || said(table, READY_PLAYING) != READY_PLAYING, "{language} has no translation");
            let shown = two_lines(&words, note_words_width(), ty::CAPTION);
            assert!(!shown.ends_with('…'), "{language}: {shown}");
        }
    }

    #[test]
    fn a_bell_row_takes_a_second_line_before_it_cuts() {
        let width = 213.0;
        assert_eq!(two_lines("ann invited you", width, ty::CAPTION), "ann invited you");
        let words = "Version 1.2.3 is available. This copy cannot update itself.";
        let shown = two_lines(words, width, ty::CAPTION);
        assert_eq!(shown.replace('\n', " "), words, "nothing is lost");
        assert_eq!(shown.lines().count(), 2);
        for line in shown.lines() {
            assert_eq!(fit(line, width, ty::CAPTION), line);
        }
        let long = two_lines(&words.repeat(4), width, ty::CAPTION);
        assert!(long.lines().count() == 2 && long.ends_with('…'));
        // A script without spaces breaks between characters.
        let cjk = "这个版本不能自己更新请从发布页面下载新版本".repeat(2);
        let shown = two_lines(&cjk, width, ty::CAPTION);
        assert!(shown.lines().count() == 2 && cjk.starts_with(shown.lines().next().unwrap()));
    }

    #[test]
    fn every_emoji_of_the_picker_has_a_name_of_its_own() {
        assert_eq!(emoji_name("🔥"), "fire hot lit");
        assert!(emoji::GROUPS.iter().flat_map(|g| g.emoji).all(|(e, _)| !emoji_name(e).is_empty()));
    }

}
