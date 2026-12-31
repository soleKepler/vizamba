//! Notices, the choice box and the update box.

use iced::widget::column;

use super::*;

impl App {
    /// The result of something the user did: the notice, and the status line in Settings.
    pub(super) fn tell(&mut self, words: impl Into<String>) {
        let words = words.into();
        self.notify(words.clone());
        self.server_status = words;
    }

    /// Open the Song info dialog with what is known at once, and the audio facts a moment later.
    pub(super) fn show_song_info(&mut self, title: String, artist: Option<String>, album: Option<String>, song_id: Option<String>, suffix: Option<String>, path: Option<std::path::PathBuf>) {
        let lyrics = lyrics_key(song_id.as_deref(), artist.as_deref(), &title, album.as_deref());
        let mut rows = vec![(i18n::tr("Title").to_string(), title.clone())];
        if let Some(a) = artist {
            rows.push((i18n::tr("Artist").to_string(), a));
        }
        if let Some(a) = album {
            rows.push((i18n::tr("Album").to_string(), a));
        }
        if let Some(sid) = &song_id {
            let stars = self.rating_of(sid, None);
            if stars > 0 {
                rows.push((i18n::tr("Rating").to_string(), i18n::trf("{} of 5", &[stars.to_string()])));
            }
        }
        // In which playlists the song is (as far as they are known).
        let playlists: Vec<String> = match &song_id {
            Some(sid) => self.playlists.iter().filter(|p| self.playlist_songs.get(&p.id).is_some_and(|set| set.contains(sid))).map(|p| p.name.clone()).collect(),
            None => Vec::new(),
        };
        self.song_info_lyrics = lyrics.map(|key| self.song_lyrics(key));
        self.dialog = Some(Dialog::SongInfo(title, rows));
        // The answer names the dialog it belongs to: a late one for a song that is no longer shown is dropped.
        self.song_info_gen += 1;
        let gen = self.song_info_gen;
        let (storage, lib) = (self.storage.clone(), self.library.clone());
        self.spawn(async move {
            let rows = tokio::task::spawn_blocking(move || song_facts(path, song_id, suffix, playlists, storage, lib)).await.unwrap_or_default();
            Message::SongInfoLoaded(gen, rows)
        });
    }

    /// Keep one song offline: download it and remember that it is to be kept (and protected from
    /// the cache's clean-up).
    pub(super) fn keep_song(&mut self, song: &Song) {
        if vizamba_storage::is_local(&song.id) {
            return; // it is already on this computer
        }
        let record = sm::OfflineAlbum { id: format!("song:{}", song.id), name: song.title.clone(), songs: vec![(song.id.clone(), song.suffix.clone())] };
        if self.offline.iter().any(|o| o.id == record.id) {
            return;
        }
        self.cache_song(&song.id, song.suffix.as_deref());
        let kept = record.clone();
        self.write_later("save the kept song", move |s| s.cache().put_offline_album(&kept));
        self.offline.push(record);
    }

    /// Say something short to the user, above the bottom edge of the page.
    pub(super) fn notify(&mut self, words: impl Into<String>) {
        self.notice = Some((words.into(), now_ms()));
        self.notice_undo = None;
        self.notice_log = None;
        self.notice_copied = false;
        self.notice_song = None;
        self.notice_open = None;
        self.notice_leave = None;
        self.notice_invite = None;
        self.notice_sync = None;
    }

    /// A notice the user still has to answer, or one that follows work still running: it stays until that is done.
    pub(super) fn notice_held(&self) -> bool {
        self.notice_leave.is_some() || self.notice_sync.as_ref().is_some_and(|s| s.running)
    }

    /// How long the notice on screen stays (a party invitation longer: it has to be read and decided on).
    pub(super) fn notice_life(&self) -> u64 {
        if self.notice_invite.is_some() { motion::INVITE_NOTICE } else { motion::NOTICE }.as_millis() as u64
    }

    /// A notice nobody asked for (a skipped song, a sound device that went away): it never pushes away a notice
    /// that still offers Undo, but waits until that one is gone.
    pub(super) fn notify_auto(&mut self, words: impl Into<String>) {
        self.notify_auto_with_log(words, None);
    }

    /// The same, with the technical detail for COPY ERROR LOG (an error nobody asked for, like a skipped song).
    pub(super) fn notify_auto_with_log(&mut self, words: impl Into<String>, log: Option<String>) {
        let words = words.into();
        if self.notice.is_some() && (self.notice_undo.is_some() || self.notice_leave.is_some() || self.notice_invite.is_some() || self.notice_held()) {
            self.deferred_notice = Some((words, log));
            return;
        }
        match log {
            Some(detail) => self.notify_error(words, detail),
            None => self.notify(words),
        }
    }

    /// Show a notice that waited for an Undo notice, once the screen is free.
    pub(super) fn show_deferred_notice(&mut self) {
        if self.notice.is_none() {
            if let Some((words, log)) = self.deferred_notice.take() {
                self.notify_auto_with_log(words, log);
            }
        }
    }

    /// An error: the notice also offers COPY ERROR LOG, so the user can send what went wrong to the developer.
    pub(super) fn notify_error(&mut self, words: impl Into<String>, detail: impl std::fmt::Display) {
        let words = words.into();
        self.notify(words.clone());
        self.notice_log = Some(error_log(&words, &detail.to_string()));
    }

    pub(super) fn notify_undo(&mut self, words: impl Into<String>, undo: UndoAction) {
        self.notify(words);
        if !self.undoing {
            self.notice_undo = Some(undo);
        }
    }

    /// The accent line along a notice's bottom edge: `left` (0 to 1) of it is accent, the rest the frame's colour.
    /// With `run` (when its time started and how long it is) it shrinks by itself, frame by frame.
    pub(super) fn cooldown_line(&self, left: f32, run: Option<(u64, u64)>) -> Element<'_, Message> {
        // It runs along the straight part of the bottom edge only, so it never pokes out of a rounded corner.
        motion::cooldown(left, run, stroke::RAIL, pal().soft, self.accent, pal().border_strong, i18n::is_rtl()).into()
    }

    /// The small notice above the clicked object: the same card, icon and accent cooldown line as the notice box, but
    /// it sits on the object, takes no clicks and goes by itself after `motion::NOTICE`.
    pub(super) fn pin_notice_layer(&self) -> Option<Element<'_, Message>> {
        let (words, at, shown) = self.pin_notice.as_ref()?;
        let left = 1.0 - (now_ms().saturating_sub(*shown) as f32 / motion::NOTICE.as_millis() as f32).clamp(0.0, 1.0);
        let text_w: f32 = words.chars().map(em_of).sum::<f32>() * ty::BODY;
        let w = (text_w + 2.0 * space::M + icon_size::S + space::M).min(size::NOTICE_MAX_W).min((self.window.width - 2.0 * space::XS).max(0.0));
        let x = (at.x - w / 2.0).clamp(space::XS, (self.window.width - w - space::XS).max(space::XS));
        let line = row![icon(ph::INFO, icon_size::S).color(pal().text_secondary), text(words.clone()).size(ty::BODY).color(pal().text_primary).wrapping(iced::widget::text::Wrapping::Word)].spacing(space::M).align_y(Alignment::Center);
        let card: Element<'_, Message> = container(column![container(line).padding([space::S, space::M]), self.cooldown_line(left, Some((*shown, motion::NOTICE.as_millis() as u64)))]).width(Length::Fixed(w)).style(|_| card_style()).into();
        // It comes in like a popup: it fades in (a veil over the card goes away) and slides up `space.s` into place.
        let t = if self.animations { (now_ms().saturating_sub(*shown) as f32 / motion::ENTER.as_millis() as f32).clamp(0.0, 1.0) } else { 1.0 };
        let (seen, to_rise) = motion::coming(t);
        let card: Element<'_, Message> = if seen < 1.0 {
            let veil = alpha(pal().bg_base, 1.0 - seen);
            stack![card, container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| container::Style { background: Some(Background::Color(veil)), ..Default::default() })].into()
        } else {
            card
        };
        // Its bottom edge is `space.m` above the pointer (the clicked object is under it), lower by the slide still to go.
        let below = (self.window.height - at.y + space::M - to_rise * motion::RISE).max(0.0);
        Some(container(card).width(Length::Fixed(w + x)).height(Length::Fill).align_y(iced::alignment::Vertical::Bottom).padding(Padding { left: x, bottom: below, ..Padding::ZERO }).into())
    }

    pub(super) fn notice_layers(&self, page: Rectangle) -> Vec<Element<'_, Message>> {
        let inner_w = (page.width - 2.0 * space::L).max(0.0);
        let update_w = size::UPDATE_BOX_W.min(inner_w);
        let mut col = column![].spacing(space::XS).align_x(Alignment::Center);
        let mut any = false;
        if let Some((words, shown_at)) = &self.notice {
            let look = self.notice_look(*shown_at);
            let undo = self.notice_undo.is_some();
            let leaving = self.leave_buttons();
            let mut words_text = text(words.clone()).size(ty::BODY).color(pal().text_primary).wrapping(iced::widget::text::Wrapping::Word);
            if look.wide {
                words_text = words_text.width(Length::Fill);
            }
            let mut line = row![icon(look.glyph, icon_size::S).color(pal().text_secondary), words_text].spacing(space::M).align_y(Alignment::Center);
            if undo {
                line = line.push(text_button(i18n::tr("UNDO"), self.accent, false).on_press(Message::UndoNotice));
            }
            if let Some(song) = &self.notice_song {
                line = line.push(self.item_action(ph::PLAY, true, i18n::tr("Play"), Some(Message::PlaySong(Box::new(song.clone())))));
                line = line.push(self.item_action(ph::QUEUE, false, i18n::tr("Add to queue"), Some(Message::AddToQueue(Box::new(song.clone())))));
            }
            if let Some(open) = &self.notice_open {
                line = line.push(primary_button(i18n::tr("OPEN"), self.accent).on_press(open.clone()));
            }
            if self.notice_log.is_some() {
                let label = if self.notice_copied { i18n::tr("COPIED") } else { i18n::tr("COPY ERROR LOG") };
                line = line.push(text_button(label, self.accent, self.notice_copied).on_press(Message::CopyErrorLog));
            }
            let running = (!self.notice_hover && !self.notice_held()).then(|| (*shown_at, self.notice_life()));
            let cooldown = self.cooldown_line(look.left, running);
            // Buttons that answer a question sit under its words, in the words' column.
            let mut inside = column![line].spacing(space::XS);
            let answers: Option<Element<'_, Message>> = leaving.or_else(|| {
                self.notice_invite.map(|id| {
                    row![primary_button(i18n::tr("JOIN"), self.accent).on_press(Message::PartyAccept(id)), quiet_button(i18n::tr("DISMISS"), self.accent).on_press(Message::DismissNotice)].spacing(space::XS).wrap().into()
                })
            }).or_else(|| {
                self.notice_sync.as_ref().filter(|s| !s.running && !s.done).map(|_| row![text_button(i18n::tr("SYNC LIBRARY"), self.accent, false).on_press(Message::SyncForSuggestion)].into())
            });
            if let Some(buttons) = answers {
                inside = inside.push(container(buttons).padding(Padding { left: icon_size::S + space::M, ..Padding::ZERO }));
            }
            let note = self.note_card(inside.into(), cooldown, inner_w);
            // The notice owns the pointer inside its bounds: clicks and hovers do not reach what is behind it (the wheel
            // still scrolls the page), and a click on its words closes it.
            col = col.push(
                mouse_area(tip(note, i18n::tr("Click to dismiss")))
                    .on_enter(Message::NoticeHover(true))
                    .on_exit(Message::NoticeHover(false))
                    .on_press(Message::DismissNotice)
                    .on_right_press(Message::Noop)
                    .on_middle_press(Message::Noop)
                    .interaction(mouse::Interaction::Idle),
            );
            any = true;
        } else if let Some((words, since)) = &self.leaving_notice {
            // In the place it had, without its buttons.
            let look = self.leaving_notice_look;
            let mut words_text = text(words.clone()).size(ty::BODY).color(pal().text_primary).wrapping(iced::widget::text::Wrapping::Word);
            if look.wide {
                words_text = words_text.width(Length::Fill);
            }
            let mut line = row![icon(look.glyph, icon_size::S).color(pal().text_secondary), words_text].spacing(space::M).align_y(Alignment::Center);
            if look.buttons {
                line = line.push(Space::new().height(Length::Fixed(size::BUTTON_H)));
            }
            let note = self.note_card(line.into(), self.cooldown_line(look.left, None), inner_w);
            col = col.push(motion::leave(*since, pal().bg_base, note));
            any = true;
        }
        if let Some(boxed) = self.fill_box(update_w) {
            col = col.push(pointer_owner(boxed));
            any = true;
        }
        if let Some(boxed) = self.support_box(update_w) {
            col = col.push(pointer_owner(boxed));
            any = true;
        }
        if let Some(boxed) = self.choice_box(update_w) {
            col = col.push(pointer_owner(boxed));
            any = true;
        }
        if let Some(boxed) = self.update_box(update_w) {
            col = col.push(pointer_owner(boxed));
            any = true;
        } else if let Some((since, boxed)) = self.leaving_update.and_then(|since| Some((since, self.update_card(update_w)?.1))) {
            col = col.push(motion::leave(since, pal().bg_base, boxed));
            any = true;
        }
        if !any {
            return Vec::new();
        }
        let below = (self.window.height - (page.y + page.height) + space::L).max(0.0);
        // Stacked boxes higher than the page scroll instead of running out of the window. The list starts at its bottom,
        // so the questions are in view.
        vec![container(themed_scroll(col, self.accent).height(Length::Shrink).anchor_bottom())
            .width(Length::Fixed(page.x + page.width))
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(iced::alignment::Vertical::Bottom)
            .padding(Padding { left: page.x, bottom: below, top: page.y + space::L, ..Padding::ZERO })
            .into()]
    }

    /// How the words of the notice on screen look right now: what kind it is in one small icon (an error, something
    /// that was done and can be undone, or news), and what is left of its time (all of it while the pointer is on it).
    pub(super) fn notice_look(&self, shown_at: u64) -> NoticeLook {
        let glyph = if self.notice_log.is_some() || self.notice_leave.is_some() { ph::WARNING } else if self.notice_undo.is_some() { ph::CHECK } else { ph::INFO };
        let left = if self.notice_hover || self.notice_held() { 1.0 } else { 1.0 - (now_ms().saturating_sub(shown_at) as f32 / self.notice_life() as f32).clamp(0.0, 1.0) };
        let buttons = self.notice_undo.is_some() || self.notice_song.is_some() || self.notice_open.is_some() || self.notice_log.is_some();
        let wide = buttons || self.notice_leave.is_some() || self.notice_invite.is_some() || self.notice_sync.is_some();
        NoticeLook { glyph, left, wide, buttons }
    }

    /// The notice's card: its words and, as its bottom border, the cooldown (an accent line along its full width that
    /// runs out over the time the notice stays).
    pub(super) fn note_card<'a>(&self, inside: Element<'a, Message>, cooldown: Element<'a, Message>, inner_w: f32) -> Element<'a, Message> {
        container(column![container(inside).padding([space::S, space::M]), cooldown]).max_width(size::NOTICE_MAX_W.min(inner_w)).style(|_| card_style()).into()
    }

    pub(super) fn choice_box(&self, width: f32) -> Option<Element<'_, Message>> {
        let (words, first, second): (String, &str, &str) = match self.choice.as_ref()? {
            Choice::PlayAvoided { avoided, .. } => (
                if *avoided == 1 {
                    i18n::tr("1 song in it is avoided. Play it too, or leave it out?").to_string()
                } else {
                    i18n::trf("{} songs in it are avoided. Play them too, or leave them out?", &[avoided.to_string()])
                },
                i18n::tr("PLAY THEM TOO"),
                i18n::tr("LEAVE THEM OUT"),
            ),
            Choice::RemoveAvoided { name, ids } => (
                if ids.len() == 1 {
                    i18n::trf("1 song of “{}” is in the queue. Remove it from the queue?", &[name.to_string()])
                } else {
                    i18n::trf("{} songs of “{}” are in the queue. Remove them from the queue?", &[ids.len().to_string(), name.to_string()])
                },
                i18n::tr("REMOVE"),
                i18n::tr("KEEP"),
            ),
            Choice::RemoveAllOffline(bytes) => (format!("{} {}", i18n::trf("Remove every offline file ({})? This cannot be undone.", &[human_size(*bytes)]), i18n::tr("The rules for keeping songs are switched off too.")), i18n::tr("REMOVE ALL"), i18n::tr("KEEP THEM")),
            Choice::ResetAll => (i18n::tr("Put every setting back to its default?").to_string(), i18n::tr("RESET"), i18n::tr("CANCEL")),
            Choice::SwitchParty { from, .. } => (i18n::trf("Leave the party you are in to join {}'s?", &[from.clone()]), i18n::tr("LEAVE AND JOIN"), i18n::tr("STAY")),
            Choice::LeaveAsDj { next } => (i18n::trf("Leave the party? {} becomes the DJ.", &[next.clone()]), i18n::tr("LEAVE"), i18n::tr("STAY")),
            Choice::IncludeLocal => (i18n::tr("Include these songs in your library?").to_string(), i18n::tr("INCLUDE"), i18n::tr("KEEP SEPARATE")),
            Choice::Mixes => (i18n::tr("Make mixes from your listening?").to_string(), i18n::tr("SWITCH ON"), i18n::tr("NO THANKS")),
            Choice::StopMixes => (i18n::tr("Stop sharing your listening for mixes?").to_string(), i18n::tr("SWITCH OFF"), i18n::tr("CANCEL")),
            Choice::MoveCache(to) => (
                i18n::trf("Keep songs in {}? Move everything that is downloaded, or only the songs you keep offline (the rest is fetched again when wanted).", &[to.display().to_string()]),
                i18n::tr("MOVE EVERYTHING"),
                i18n::tr("ONLY KEPT SONGS"),
            ),
        };
        Some(
            container(
                column![
                    text(words).size(ty::BODY).wrapping(iced::widget::text::Wrapping::Word),
                    text(match self.choice { Some(Choice::ResetAll) => format!("{} {}", i18n::tr("Your login, kept files, playlists, avoided list, own themes, equalizer profiles, Activity address, music folder and window layout stay."), i18n::tr("Esc cancels.")), _ => match self.choice { Some(Choice::MoveCache(_)) => i18n::tr("Esc keeps the folder as it is."), Some(Choice::RemoveAllOffline(_)) => i18n::tr("Esc cancels."), Some(Choice::SwitchParty { .. }) => i18n::tr("Esc keeps you in your party. The invitation waits in the Party widget."), Some(Choice::LeaveAsDj { .. }) => i18n::tr("Esc keeps you in the party."), Some(Choice::IncludeLocal) => i18n::tr("Settings > Music sources > Local music can change this. Esc asks again later."), Some(Choice::Mixes) => i18n::tr("Sends your favourites and play counts to the Activity service. Others only see the songs a mix picks. Settings > Online can change this."), Some(Choice::StopMixes) => i18n::tr("Today's playlist is deleted, and the Activity service forgets what you shared."), _ => i18n::tr("Settings > Avoided can answer this for you.") }.to_string() }).size(ty::CAPTION).color(pal().text_secondary),
                    container(row![primary_button(first, self.accent).on_press(Message::ChoiceFirst), quiet_button(second, self.accent).on_press(Message::ChoiceSecond)].spacing(space::XS).wrap()).width(Length::Fill).align_x(Alignment::End),
                ]
                .spacing(space::XS),
            )
            .width(Length::Fixed(width))
            .padding(space::M)
            .style(|_| card_style())
            .into(),
        )
    }

    pub(super) fn box_body<'a>(&self, width: f32, words: String, buttons: Vec<Element<'a, Message>>) -> Element<'a, Message> {
        if bp::of(width) == bp::Width::Compact {
            let mut r = row![].spacing(space::XS);
            for b in buttons {
                r = r.push(b);
            }
            return column![
                text(words).size(ty::BODY).wrapping(iced::widget::text::Wrapping::Word),
                container(r.wrap()).width(Length::Fill).align_x(Alignment::End),
            ]
            .spacing(space::XS)
            .into();
        }
        let mut r = row![text(words).size(ty::BODY).width(Length::Fill)].spacing(space::XS).align_y(Alignment::Center);
        for b in buttons {
            r = r.push(b);
        }
        r.into()
    }

    pub(super) fn update_button<'a>(&self) -> Element<'a, Message> {
        use update_state::Button;
        let button = self.update.button();
        let press = match button {
            Button::Check | Button::CheckAgain | Button::TryAgain => Some(Message::CheckUpdate(true)),
            Button::Download => Some(Message::DownloadUpdate),
            Button::Restart => Some(Message::RestartToUpdate),
            Button::Checking | Button::Downloading | Button::Installing | Button::None => None,
        };
        let made = holding_button(button.label(), button.turns().iter().map(|b| b.label()), self.accent, button.primary());
        made.on_press_maybe(press.filter(|_| button.enabled())).into()
    }

    /// The way out of a download that is running.
    pub(super) fn cancel_update_button<'a>(&self) -> Element<'a, Message> {
        quiet_button(i18n::tr("CANCEL"), self.accent).on_press(Message::CancelUpdate).into()
    }

    /// The words about a downloaded update, which also say what restarting costs while music plays.
    pub(super) fn ready_words(&self, words: String) -> String {
        if self.music_plays() {
            format!("{words} {}", i18n::tr("Restarting stops the music."))
        } else {
            words
        }
    }

    /// How far a download is: a bar (the accent on the track) with what has arrived, of how much, and how fast, under it.
    pub(super) fn download_meter<'a>(&self, seen: update::Snapshot) -> Element<'a, Message> {
        let accent = self.accent;
        let filled = (seen.fraction() * 1000.0).round() as u16;
        let part = |width: Length, colour: Color| container(Space::new().height(Length::Fixed(size::DOWNLOAD_BAR_H))).width(width).style(move |_| container::Style { background: Some(Background::Color(colour)), border: iced::Border { radius: pal().soft.into(), ..Default::default() }, ..Default::default() });
        let bar: Element<'a, Message> = match filled {
            0 => part(Length::Fill, pal().track).into(),
            1000 => part(Length::Fill, accent).into(),
            f => container(row![part(Length::FillPortion(f), accent), Space::new().width(Length::FillPortion(1000 - f))])
                .width(Length::Fill)
                .style(|_| container::Style { background: Some(Background::Color(pal().track)), border: iced::Border { radius: pal().soft.into(), ..Default::default() }, ..Default::default() })
                .into(),
        };
        let facts = update_state::meter_text(seen);
        let line = if facts.is_empty() { format!("{}%", seen.percent()) } else { format!("{}% · {facts}", seen.percent()) };
        column![bar, text(line).size(ty::CAPTION).color(pal().text_secondary).wrapping(iced::widget::text::Wrapping::None)].spacing(space::XS).into()
    }

    /// Whether the update box is on screen.
    pub(super) fn update_box_shown(&self) -> bool {
        match &self.update {
            UpdateState::Available(r) | UpdateState::Downloading(r, ..) | UpdateState::Ready(r, _) => self.update_hidden.as_deref() != Some(r.version.as_str()),
            _ => false,
        }
    }

    pub(super) fn update_box(&self, width: f32) -> Option<Element<'_, Message>> {
        self.update_card(width).filter(|_| self.update_box_shown()).map(|(_, card)| card)
    }

    /// The update box for the state there is, also once it has been put away (it is drawn once more as it leaves).
    pub(super) fn update_card(&self, width: f32) -> Option<(&update::Release, Element<'_, Message>)> {
        let (release, body): (&update::Release, Element<'_, Message>) = match &self.update {
            UpdateState::Available(r) => (
                r,
                self.box_body(width, i18n::trf("Vizamba {} is available.", &[(r.version).to_string()]), vec![self.update_button(), quiet_button(i18n::tr("LATER"), self.accent).on_press(Message::HideUpdateBox).into()]),
            ),
            UpdateState::Downloading(r, install, _) => {
                let words = if *install { i18n::trf("Installing Vizamba {}…", &[(r.version).to_string()]) } else { i18n::trf("Downloading Vizamba {}…", &[(r.version).to_string()]) };
                let mut buttons = vec![self.update_button()];
                if !*install {
                    buttons.push(self.cancel_update_button());
                }
                let body = self.box_body(width, words, buttons);
                match self.update.progress() {
                    Some(seen) => (r, column![body, self.download_meter(seen)].spacing(space::XS).into()),
                    None => (r, body),
                }
            }
            UpdateState::Ready(r, _) => (
                r,
                self.box_body(width, self.ready_words(i18n::trf("Vizamba {} is ready to install.", &[(r.version).to_string()])), vec![self.update_button(), quiet_button(i18n::tr("LATER"), self.accent).on_press(Message::HideUpdateBox).into()]),
            ),
            _ => return None,
        };
        Some((
            release,
            container(body)
                .width(Length::Fixed(width))
                .height(Length::Shrink)
                .padding([space::S, space::M])
                .style(|_| card_style())
                .into(),
        ))
    }
}
