//! The party widget's upper part and picking people.

use iced::widget::column;

use super::*;

/// How much of the party a widget shows: under `PARTY_COMPACT_H` one row of small squares, so the list has the room, and under
/// `PARTY_HIDE_H` only invitations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PartyForm {
    Full,
    Row,
    Invites,
}

impl PartyForm {
    pub(super) fn of(height: f32) -> PartyForm {
        if height < size::PARTY_HIDE_H {
            PartyForm::Invites
        } else if height < size::PARTY_COMPACT_H {
            PartyForm::Row
        } else {
            PartyForm::Full
        }
    }
}

/// The party's card is bright only while there is one.
fn party_inks(in_party: bool, accent: Color) -> Option<namebox::Inks> {
    in_party.then(|| namebox::cover_inks(Some(accent)))
}

/// A member's square, so that a full party stands on one line of `room`.
fn slot_side(room: f32) -> f32 {
    let most = vizamba_core::activity::PARTY_MAX as f32;
    let side = ((room - (most - 1.0) * space::XS) / most / space::XXS).floor() * space::XXS;
    side.clamp(size::AVATAR_CHAT, size::PARTY_SLOT)
}

impl App {
    /// Run one party call on the activity service, then look at the party again at once.
    pub(super) fn party_call(&mut self, op: impl for<'a> Fn(&'a vizamba_core::activity::ActivityClient) -> ServiceFuture<'a, ()> + Send + 'static) {
        let (Some(service), Some(client)) = (self.activity_client.clone(), self.server.clone()) else { return };
        let auth = client.auth_for_service();
        self.spawn(async move { Message::PartyDone(service_call(service, auth, op).await) });
    }

    /// Is an invitation to `name` still waiting for its answer? Declined or run out, they can be invited again.
    pub(super) fn invite_waits(&self, name: &str) -> bool {
        self.party_invited.get(name).is_some_and(|at| now_ms().saturating_sub(*at) < vizamba_core::activity::INVITE_TTL_MS)
    }

    /// Can `name` be invited to a party? Only people you follow (the service refuses the others), who are not blocked,
    /// not already in the party and not yet invited, and only while there is room.
    pub(super) fn can_invite(&self, name: &str) -> bool {
        self.activity_client.is_some()
            && self.share_activity
            && !self.is_me(name)
            && self.activity_following.contains(name)
            && !self.activity_blocked.iter().any(|b| b == name)
            && !self.party.as_ref().is_some_and(|p| p.members.iter().any(|m| m == name))
            && !self.invite_waits(name)
            && self.party.as_ref().is_none_or(|p| p.members.len() < vizamba_core::activity::PARTY_MAX)
    }

    pub(super) fn entry_song(&self, e: &vizamba_core::activity::Entry) -> Option<Song> {
        self.library.as_ref().and_then(|l| l.song(&e.song_id)).cloned().or_else(|| {
            serde_json::from_value(serde_json::json!({"id": e.song_id, "title": e.title, "artist": e.artist, "album": e.album, "duration": e.duration_ms / 1000})).ok()
        })
    }

    /// In a party whose DJ is someone else, and following them (music sent to another device ends that until it is played here).
    pub(super) fn follows_dj(&self) -> bool {
        // A party the service has stopped confirming holds nobody's player.
        self.activity_client.is_some() && self.share_activity && !self.handed_over && now_ms().saturating_sub(self.party_heard_ms) < PARTY_STALE_MS && self.party.as_ref().is_some_and(|p| !self.is_me(&p.leader))
    }

    /// Can Play / Pause be pressed: not following a DJ, or following one through the shared state (a listener may pause on
    /// their own and Play rejoins), or stopped from outside while the DJ plays.
    pub(super) fn may_play(&self) -> bool {
        !self.follows_dj() || self.party_engine.active() || self.can_rejoin()
    }

    /// Stopped here while the DJ plays: Play may join them again.
    pub(super) fn can_rejoin(&self) -> bool {
        (self.paused || self.finished) && self.party_leader_entry.as_ref().is_some_and(|(e, _)| e.state == vizamba_core::activity::State::Playing)
    }

    /// What a control of the player says while only the DJ may use it.
    /// A tooltip's words with the key that does the same, so the keyboard is learnt where the mouse is used.
    pub(super) fn keyed(&self, words: &str, action: Action) -> String {
        match self.keymap.bindings_for(action).first() {
            Some(b) => format!("{words} ({})", b.label()),
            None => words.to_string(),
        }
    }

    pub(super) fn player_words(&self, own: &'static str) -> &'static str {
        if self.follows_dj() { i18n::tr("The DJ controls the music") } else { own }
    }

    pub(super) fn tell_dj_drives(&mut self) {
        self.notify(i18n::tr("The DJ controls the music. Leave the party to play your own."));
    }

    /// The member's own repeat setting comes back once they no longer follow a DJ.
    pub(super) fn restore_repeat(&mut self) {
        if let Some(repeat) = self.repeat_before_party.take() {
            self.queue.repeat = repeat;
            self.preload_next();
        }
    }

    /// In a party and not its DJ: follow what the DJ plays. Only a change of the DJ's (a new song, play or pause) is
    /// acted on; a member who drifts far from the DJ is put back.
    pub(super) fn party_sync(&mut self) {
        let Some(party) = self.party.clone() else {
            self.party_key = None;
            self.restore_repeat();
            return;
        };
        if self.is_me(&party.leader) {
            self.party_key = None;
            self.restore_repeat();
            return;
        }
        // A song of the DJ's never loops here: what comes next is theirs to say.
        if self.queue.repeat != Repeat::Off {
            self.repeat_before_party.get_or_insert(self.queue.repeat);
            self.queue.repeat = Repeat::Off;
            self.preload_next();
        }
        if self.handed_over {
            if self.paused || self.finished {
                return;
            }
            (self.handed_over, self.party_key) = (false, None);
        }
        // The DJ writes the party's shared state: the shared engine follows it (`party_engine`).
        if self.party_engine.active() {
            return;
        }
        let Some((e, _)) = self.party_leader_entry.clone() else { return };
        if e.user != party.leader {
            return;
        }
        let playing = e.state == vizamba_core::activity::State::Playing;
        // The entry's age already runs to now (counting the time since it was read as well would age it twice).
        let age = if playing { now_ms().saturating_sub(e.updated_at_ms).min(90_000) } else { 0 };
        let target_ms = e.position_ms + age;
        // A new DJ on the same song is no change for the player (a handover must not seek anyone).
        let key = (String::new(), e.song_id.clone(), playing);
        let mine = self.queue.current().and_then(|id| self.queue.meta(id)).and_then(|m| m.server_id().map(str::to_string));
        // Not on the DJ's song (it could not start, or ended at once): tried again every so often, not only on a change.
        if self.party_key.as_ref() == Some(&key) && mine.as_deref() != Some(e.song_id.as_str()) && now_ms().saturating_sub(self.party_tried_ms) >= PARTY_RETRY_MS {
            self.party_key = None;
        }
        if self.party_key.as_ref() != Some(&key) {
            self.party_tried_ms = now_ms();
            self.party_key = Some(key);
            if mine.as_deref() != Some(e.song_id.as_str()) {
                if let Some(song) = self.entry_song(&e) {
                    self.party_driving = true;
                    self.update_inner(Message::PlaySong(Box::new(song)));
                    self.party_driving = false;
                }
            }
            self.party_seek(target_ms, playing);
        } else if playing && !self.paused && !self.finished && mine.as_deref() == Some(e.song_id.as_str()) && ((self.position * 1000.0) as i64 - target_ms as i64).abs() > PARTY_DRIFT_MS {
            self.party_seek(target_ms, true);
        }
    }

    pub(super) fn party_seek(&mut self, ms: u64, playing: bool) {
        if let Some(p) = &self.player {
            // Between two songs, a DJ at the ended one's end asks for nothing: seeking forward there would move this member on.
            if p.waiting().is_none() || Duration::from_millis(ms) < p.position() {
                p.seek(Duration::from_millis(ms));
            }
            p.set_paused(!playing);
            self.paused = !playing;
            self.finished = false;
            self.position = ms as f64 / 1000.0;
            self.media_dirty = 3;
        }
    }

    /// One square of the party: a member's picture, with a crown on the DJ. On the bright card (`inks`) its frame and crown
    /// are the card's ink, since the accent would not show there.
    fn party_slot(&self, name: &str, dj: bool, side: f32, inks: Option<namebox::Inks>) -> Element<'_, Message> {
        let w = if dj { stroke::SELECTED } else { stroke::HAIRLINE };
        let inner = side - 2.0 * w;
        let (mark, on_mark) = inks.map_or((self.accent, pal().bg_base), |i| (i.words, i.right));
        let quiet = inks.map_or(pal().border_strong, |i| alpha(i.words, ui::theme::namebox::ICON_EDGE));
        let mut stacked = stack![self.avatar_rounded(name, inner, pal().soft - w)].width(Length::Fixed(inner)).height(Length::Fixed(inner));
        if dj {
            let badge = container(icon(ph::CROWN, icon_size::XS).color(on_mark))
                .center(Length::Fixed(size::PARTY_BADGE))
                .style(move |_| container::Style { background: Some(Background::Color(mark)), ..Default::default() });
            stacked = stacked.push(container(badge).width(Length::Fill).height(Length::Fill).align_x(Alignment::End).align_y(iced::alignment::Vertical::Bottom));
        }
        let framed = container(stacked).padding(w).style(move |_| container::Style { border: iced::Border { color: if dj { mark } else { quiet }, width: w, radius: pal().soft.into() }, ..Default::default() });
        let words = if dj { i18n::trf("{} (DJ)", &[name.to_string()]) } else { name.to_string() };
        let own = self.is_me(name);
        if own {
            // Your own square opens your profile; the right-click menu keeps Leave the party.
            let square = button(framed).padding(0.0).style(bare_button(pal().text_primary, pal().text_primary)).on_press(Message::ShowUser(name.to_string()));
            let words = if self.party.is_some() { i18n::tr("Open your profile (right-click: leave the party)") } else { i18n::tr("Open your profile") };
            return mouse_area(tip(square, words)).on_right_press(Message::PartyMemberMenu(name.to_string())).into();
        }
        tip(button(framed).padding(0.0).style(bare_button(pal().text_primary, pal().text_primary)).on_press(Message::PartyMemberMenu(name.to_string())), &words)
    }

    /// The empty square: press it to pick someone to invite.
    fn party_empty_slot(&self, side: f32, inks: Option<namebox::Inks>) -> Element<'_, Message> {
        let plus = icon(ph::PLUS, icon_size::M);
        let square = match inks {
            Some(i) => button(container(plus).center(Length::Fill)).style(box_button(i.words, true)),
            None => button(container(plus.color(pal().text_secondary)).center(Length::Fill)).style(outline_button(self.accent, self.party_pick)).raised(),
        };
        let square = square.width(Length::Fixed(side)).height(Length::Fixed(side)).padding(0.0).on_press(Message::TogglePartyPick);
        let probed = probe::probe_with(square, move |rect, _| {
            self.react_anchors.borrow_mut().insert("__party".to_string(), rect);
        });
        tip(probed, i18n::tr("Invite someone you follow"))
    }

    pub(super) fn party_section(&self, form: PartyForm, width: f32) -> Option<Element<'_, Message>> {
        if self.activity_client.is_none() || !self.share_activity {
            return None;
        }
        let mut col = column![].spacing(space::S).width(Length::Fill);
        for (n, inv) in self.party_invites.iter().enumerate() {
            // One primary button in the box: the first invitation's; the others are secondary.
            let accept = if n == 0 { primary_button(i18n::tr("ACCEPT"), self.accent) } else { text_button(i18n::tr("ACCEPT"), self.accent, false) };
            // The words and the picture on one line, the buttons under them (they never squeeze the words).
            let line = column![
                row![
                    container(self.avatar_view(&inv.from, size::AVATAR_CHAT)),
                    text(i18n::trf("{} invited you to a party", &[inv.from.clone()])).size(ty::CAPTION).color(pal().text_primary).width(Length::Fill),
                ]
                .spacing(space::S)
                .align_y(Alignment::Center),
                row![accept.on_press(Message::PartyAccept(inv.party_id)), quiet_button(i18n::tr("DECLINE"), self.accent).on_press(Message::PartyDecline(inv.party_id))].spacing(space::XS).wrap(),
            ]
            .spacing(space::XS);
            col = col.push(line);
        }
        let sides = queue_row_padding();
        if form == PartyForm::Invites {
            return (!self.party_invites.is_empty()).then(|| container(col).padding(sides).into());
        }
        let col = col.push(self.party_card(form, width - sides.left - sides.right));
        // A step further from the list than the lines inside it stand apart.
        Some(container(col).padding(Padding { bottom: space::S, ..sides }).into())
    }

    /// The party's card, `width` wide: bright in the accent while there is a party, plain without one. In a short widget it is
    /// one row of small squares.
    fn party_card(&self, form: PartyForm, width: f32) -> Element<'_, Message> {
        let inks = party_inks(self.party.is_some(), self.accent);
        let me = self.party_me();
        let members: Vec<String> = self.party.as_ref().map_or_else(|| vec![me.clone()], |p| p.members.clone());
        let leader = self.party.as_ref().map(|p| p.leader.clone());
        let pad = if form == PartyForm::Row { space::XS } else { space::S };
        let side = if form == PartyForm::Row { size::AVATAR_CHAT } else { slot_side(width - 2.0 * pad) };
        let mut slots = row![].spacing(space::XS).align_y(Alignment::Center);
        for m in &members {
            slots = slots.push(self.party_slot(m, leader.as_deref() == Some(m.as_str()), side, inks));
        }
        if members.len() < vizamba_core::activity::PARTY_MAX {
            slots = slots.push(self.party_empty_slot(side, inks));
        }
        let leave = inks.map(|i| self.box_action(ph::SIGN_OUT, false, i18n::tr("Leave the party"), Some(Message::PartyLeave), i));
        let inside: Element<'_, Message> = if form == PartyForm::Row {
            row![slots, Space::new().width(Length::Fill)].push(leave).spacing(space::XS).align_y(Alignment::Center).into()
        } else {
            let (title, line) = match &leader {
                Some(l) if *l == me => (i18n::tr("You're the DJ").to_string(), i18n::tr("What you play, everyone hears.")),
                Some(l) => (i18n::trf("{} is the DJ", &[l.clone()]), i18n::tr("You hear what they play.")),
                None => (i18n::tr("Start a party").to_string(), i18n::tr("Invite people you follow to listen together.")),
            };
            let room = (width - 2.0 * pad - if leave.is_some() { size::TARGET + space::XS } else { 0.0 }).max(space::XXL);
            let shown = fit_measured(&title, room, |t| drawn_width(t, ty::SUBTITLE, title_font()));
            let (strong, weak) = inks.map_or((pal().text_primary, pal().text_secondary), |i| (i.words, i.words));
            let name = text(shown.clone()).size(ty::SUBTITLE).font(title_font()).color(strong).wrapping(iced::widget::text::Wrapping::None);
            let words = column![cut_tip(&title, &shown, name), text(line).size(ty::CAPTION).color(weak)].spacing(space::XXS).width(Length::Fill);
            column![row![words].push(leave).spacing(space::XS).align_y(Alignment::Start), slots].spacing(space::S).into()
        };
        let inside = container(inside).width(Length::Fill).padding(pad);
        match inks {
            Some(i) => namebox::still_box(i, Color::WHITE, cover_radius(size::SONG_CARD_H).into(), inside),
            None => inside.style(card_face(self.accent, None)).into(),
        }
    }

    /// The list of people you follow, opened from the empty square.
    pub(super) fn party_pick_view(&self) -> Element<'_, Message> {
        let mut names: Vec<String> = self.activity_following.iter().filter(|n| self.can_invite(n)).cloned().collect();
        names.sort_by_key(|n| n.to_lowercase());
        let seen = self.react_anchors.borrow().get("__party").copied().unwrap_or_else(|| Rectangle::new(Point::new(space::M, self.window.height / 2.0), Size::new(size::PARTY_SLOT, size::PARTY_SLOT)));
        let anchor = Rectangle::new(Point::new(seen.x, seen.y - self.chrome()), seen.size());
        self.person_pick_view(i18n::tr("Invite to the party"), i18n::tr("Nobody to invite. Follow someone first."), names, Message::PartyInviteUser, anchor, Message::ClosePartyPick)
    }

    /// The one list of people to choose from (a popover): who to invite to the party, who to suggest something to.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn person_pick_view(&self, title: &str, empty: &str, names: Vec<String>, pick: fn(String) -> Message, anchor: Rectangle, close: Message) -> Element<'_, Message> {
        let shown = names.len().clamp(1, size::PARTY_PICK_ROWS);
        let mut list = column![].spacing(0.0);
        if names.is_empty() {
            list = list.push(container(text(empty.to_string()).size(ty::CAPTION).color(pal().text_secondary)).height(Length::Fixed(size::MENU_ROW_H)).align_y(Alignment::Center));
        }
        for n in names {
            let line = row![self.avatar_view(&n, size::AVATAR_CHAT), text(n.clone()).size(ty::BODY).color(pal().text_primary).width(Length::Fill)]
                .spacing(space::S)
                .align_y(Alignment::Center);
            list = list.push(button(line).width(Length::Fill).height(Length::Fixed(size::MENU_ROW_H)).padding([0.0, space::XS]).style(row_button(self.accent, false)).on_press(pick(n)));
        }
        let list_h = shown as f32 * size::MENU_ROW_H;
        let header = container(label(title)).height(Length::Fixed(size::OPTIONS_HEADER_H)).align_y(Alignment::Center);
        let card_h = 2.0 * space::M + size::OPTIONS_HEADER_H + space::S + list_h;
        let card = container(column![header, themed_scroll(list, self.accent).height(Length::Fixed(list_h))].spacing(space::S))
            .width(Length::Fixed(size::PARTY_CARD_W))
            .height(Length::Fixed(card_h))
            .padding(space::M)
            .style(|_| card_style());
        let card: Element<'_, Message> = mouse_area(self.appear_sized(card.into(), Length::Fixed(size::PARTY_CARD_W), Length::Fixed(card_h))).on_press(Message::Noop).on_right_press(Message::Noop).interaction(mouse::Interaction::Idle).into();
        self.popover(anchor, card, size::PARTY_CARD_W, card_h, close)
    }

    /// Who a suggestion can go to: the party's other members, or, with no party, the people you follow.
    pub(super) fn suggest_candidates(&self) -> Vec<String> {
        let mut names: Vec<String> = match &self.party {
            Some(p) => p.members.clone(),
            None => self.activity_following.iter().cloned().collect(),
        };
        names.retain(|n| !self.is_me(n) && !self.activity_blocked.iter().any(|b| b == n));
        names.sort_by_key(|n| n.to_lowercase());
        names
    }

    pub(super) fn suggest_pick_view(&self) -> Element<'_, Message> {
        let anchor = Rectangle::new(self.suggest_at, Size::new(1.0, 1.0));
        let empty = if self.party.is_some() { i18n::tr("Nobody else is in the party.") } else { i18n::tr("Nobody to suggest it to. Follow someone first.") };
        self.person_pick_view(i18n::tr("Suggest to"), empty, self.suggest_candidates(), Message::SuggestTo, anchor, Message::CloseSuggest)
    }

    /// The song that plays, when the bar may offer to suggest it: it is a server song this library knows, and there is
    /// the activity service and someone to suggest it to (the same conditions as the song menu's entry).
    pub(super) fn bar_suggest_song(&self) -> Option<Song> {
        let id = self.queue.current().and_then(|id| self.queue.meta(id)).and_then(|m| m.id.clone())?;
        (self.can_suggest() && !vizamba_storage::is_local(&id) && !self.suggest_candidates().is_empty()).then(|| self.library.as_ref().and_then(|l| l.song(&id)).cloned()).flatten()
    }

    /// The bar's Suggest to someone, one of the song's own buttons (between add to playlist and info).
    pub(super) fn suggest_button(&self, song: &Song) -> Element<'_, Message> {
        self.bar_action(ph::SHARE_NETWORK, false, i18n::tr("Suggest to someone"), Some(Message::OpenSuggest(SuggestItem::Song(Box::new(song.clone())))))
    }

    /// May things be suggested (the activity service is there and online activity is on)?
    pub(super) fn can_suggest(&self) -> bool {
        self.activity_client.is_some() && self.share_activity
    }

    pub(super) fn fixed_row(e: Element<'_, Message>) -> Element<'_, Message> {
        container(e).width(Length::Fill).height(Length::Fixed(size::SETTING_ROW_H)).align_y(Alignment::Center).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn party_forms() {
        for (height, form) in [(600.0, PartyForm::Full), (480.0, PartyForm::Full), (400.0, PartyForm::Row), (320.0, PartyForm::Row), (300.0, PartyForm::Invites)] {
            assert_eq!(PartyForm::of(height), form, "a widget {height} high");
        }
        let accent = Color::from_rgb8(0xFF, 0x7A, 0x1A);
        assert!(party_inks(true, accent).is_some(), "a party is bright, in one row too");
        assert!(party_inks(false, accent).is_none(), "no party: the plain card");
    }

    #[test]
    fn five_squares_fit_one_line() {
        let five = |side: f32| 5.0 * side + 4.0 * space::XS;
        for room in [232.0, 264.0, 300.0] {
            let side = slot_side(room);
            assert!(five(side) <= room, "{side} in {room}");
            assert!(side >= size::AVATAR_CHAT && side % 4.0 == 0.0);
        }
        assert_eq!(slot_side(264.0), 44.0, "the widget at its usual width");
        assert_eq!(slot_side(800.0), size::PARTY_SLOT, "never larger than a square is");
    }
}
