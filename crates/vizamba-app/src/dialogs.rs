//! Dialogs and pop-ups.

use iced::widget::column;

use super::*;

impl App {
    /// The edit bar: fixed at the top, full width, only present in Edit Mode.
    pub(super) fn edit_bar(&self) -> Element<'_, Message> {
        let accent = self.accent;
        let title_words = if self.home_focus { self.focus_title() } else { i18n::tr("EDIT MODE").to_string() };
        let title = row![
            icon(if self.home_focus { ph::CROSSHAIR } else { ph::PENCIL_SIMPLE }, icon_size::S).color(accent),
            text(title_words.clone()).size(ty::BODY).font(body_bold()).color(accent).wrapping(iced::widget::text::Wrapping::None),
        ]
        .spacing(space::XS)
        .align_y(Alignment::Center);
        let mut wanted: Vec<(&'static str, char, Message)> = Vec::new();
        if !self.home_focus {
            wanted.push((i18n::tr("+ NEW WIDGET"), ph::PLUS, Message::OpenPopup(Popup::Widgets)));
            wanted.push((i18n::tr("INFO"), ph::INFO, Message::OpenPopup(Popup::Info)));
            wanted.push((i18n::tr("RESET TO DEFAULT"), ph::ARROW_COUNTER_CLOCKWISE, Message::ResetLayout));
            wanted.push((i18n::tr("SHORTCUTS"), ph::KEYBOARD, Message::OpenPopup(Popup::Shortcuts)));
        } else {
            wanted.push((i18n::tr("INFO"), ph::INFO, Message::OpenPopup(Popup::Info)));
        }
        let words_w = |w: &str| w.chars().map(em_of).sum::<f32>() * ty::CAPTION + 2.0 * space::M;
        let done_w = words_w(i18n::tr("DONE"));
        let title_w = icon_size::S + space::XS + title_words.chars().map(em_of).sum::<f32>() * ty::BODY;
        let dots_w = size::TARGET;
        let room = self.window.width - 2.0 * space::S - title_w - done_w - 2.0 * space::M;
        let mut shown = wanted.len();
        let used = |n: usize| -> f32 { wanted[..n].iter().map(|(w, _, _)| words_w(w) + space::XS).sum::<f32>() + if n < wanted.len() { dots_w + space::XS } else { 0.0 } };
        while shown > 0 && used(shown) > room {
            shown -= 1;
        }
        let mut bar = row![title, Space::new().width(Length::Fixed(space::S))].spacing(space::XS).align_y(Alignment::Center);
        for (words, _, msg) in &wanted[..shown] {
            bar = bar.push(edit_words(*words, accent, false).on_press(msg.clone()));
        }
        if shown < wanted.len() {
            // In the menu the words are sentence case like every other menu's, and the plus of "+ NEW WIDGET" is the icon.
            let sentence = |w: &str| -> String {
                let w = w.trim_start_matches("+ ");
                let lower = w.to_lowercase();
                let mut c = lower.chars();
                c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
            };
            let items: Vec<MenuItem> = wanted[shown..].iter().map(|(w, g, m)| MenuItem::new(Group::Layout, *g, sentence(w), m.clone())).collect();
            bar = bar.push(tip(icon_box(ph::DOTS_THREE, icon_size::S, size::TARGET).style(edit_button(accent, false)).raised().on_press(Message::LinkMenu(items)), i18n::tr("More")));
        }
        bar = bar.push(Space::new().width(Length::Fill));
        bar = bar.push(edit_words(i18n::tr("DONE"), accent, true).on_press(Message::ApplyEdit));
        container(bar)
            .width(Length::Fill)
            .height(Length::Fixed(EDIT_BAR_H))
            .padding([0.0, space::S])
            .align_y(Alignment::Center)
            .style(|_| card_style())
            .into()
    }

    /// Playlist dialogs: a card over a dimmed backdrop.
    /// The open dialog, or one that has been closed since `leaving`: the same tree, but nothing in it can be touched.
    pub(super) fn dialog_view(&self, dialog: &Dialog, leaving: Option<Instant>) -> Element<'_, Message> {
        let accent = self.accent;
        // The dialog's answer (true) is the primary button; the way out is quiet.
        let btn = |label: &str, on: bool, msg: Message| {
            if on { primary_button(label.to_string(), accent).on_press(msg) } else { text_button(label.to_string(), accent, false).on_press(msg) }
        };
        // The answer of a dialog that asks for a name: held back while there is none.
        let named_answer = |label: &str, msg: Message| primary_button(label.to_string(), accent).on_press_maybe((!self.dialog_input.trim().is_empty()).then_some(msg));
        let way_out = |label: &str, msg: Message| quiet_button(label.to_string(), accent).on_press(msg);
        // The name a title holds: the whole of it is in the tooltip when the title cuts it.
        let mut named: Option<String> = None;
        let (title, body): (String, Element<'_, Message>) = match dialog {
            Dialog::AddToPlaylist(song, name) => {
                let mut list = column![].spacing(0.0);
                // A mix is not offered: Vizamba alone fills it.
                for p in self.playlists.iter().filter(|p| !vizamba_core::mixes::is_mix(p) && !self.is_smart(&p.id)) {
                    // A server's playlist cannot hold a file of this device: its row is faded, and a line says why.
                    let takes = playlist::playlist_takes(p, song);
                    // A playlist that already has the song says so, and cannot be chosen.
                    let already = self.playlist_songs.get(&p.id).is_some_and(|set| set.contains(song)) || self.adding.contains(&(p.id.clone(), song.clone()));
                    let (name_colour, note): (Color, Element<'_, Message>) = if !takes {
                        (pal().text_disabled, text(p.song_count.map(|n| count(n as usize, "song")).unwrap_or_default()).size(ty::CAPTION).color(pal().text_disabled).into())
                    } else if already {
                        (
                            pal().text_disabled,
                            row![icon(ph::CHECK, icon_size::XS).color(pal().text_secondary), text(i18n::tr("Already in it")).size(ty::CAPTION).color(pal().text_secondary)]
                                .spacing(space::XXS)
                                .align_y(Alignment::Center)
                                .into(),
                        )
                    } else {
                        (
                            pal().text_primary,
                            text(p.song_count.map(|n| count(n as usize, "song")).unwrap_or_default()).size(ty::CAPTION).color(pal().text_secondary).into(),
                        )
                    };
                    // What the dialog leaves the name beside the count, or "Already in it" with its tick.
                    let note_words = if already && takes { i18n::tr("Already in it").to_string() } else { p.song_count.map(|n| count(n as usize, "song")).unwrap_or_default() };
                    let room = size::DIALOG_W - 2.0 * space::L - 2.0 * space::S - space::M - icon_size::XS - space::XXS - note_words.chars().map(em_of).sum::<f32>() * ty::CAPTION;
                    let shown = name_words(&p.name, room, self.tag_room(&p.id), name_width);
                    let choice = button(row![self.marked_name(&p.name, &p.id, room, Some(name_colour)), note].spacing(space::M).align_y(Alignment::Center))
                        .width(Length::Fill)
                        .padding([space::XS, space::S])
                        .style(row_button(accent, false))
                        .on_press_maybe((takes && !already).then(|| Message::AddToPlaylist(p.id.clone(), song.clone(), p.name.clone())));
                    list = list.push(cut_tip(&p.name, &shown, choice));
                }
                let mut body = column![container(themed_scroll(list, accent)).max_height(size::PICKER_MAX_H)].spacing(space::M);
                if self.playlists.iter().any(|p| !vizamba_core::mixes::is_mix(p) && !self.is_smart(&p.id) && !playlist::playlist_takes(p, song)) {
                    body = body.push(text(i18n::tr("The server cannot hold files from this device.")).size(ty::CAPTION).color(pal().text_secondary));
                }
                let body = body.push(btn(i18n::tr("NEW PLAYLIST WITH THIS SONG"), true, Message::OpenNewPlaylist(Some(song.clone()))));
                named = Some(name.clone());
                (named_title(i18n::tr("Add “{}” to a playlist"), name, title_width), body.into())
            }
            Dialog::NewPlaylist(_) => (
                i18n::tr("New playlist").to_string(),
                column![
                    self.field(
                        Field::Dialog,
                        text_input(i18n::tr("Playlist name"), &self.dialog_input)
                            .on_input(Message::DialogInput)
                            .on_submit(Message::CreatePlaylist)
                            .padding(field_padding())
                            .size(ty::BODY)
                            .line_height(field_line())
                            .style(input_style(accent)),
                    ),
                    row![named_answer(i18n::tr("CREATE"), Message::CreatePlaylist), way_out(i18n::tr("CANCEL"), Message::CloseDialog)].spacing(space::XS),
                ]
                .spacing(space::M)
                .into(),
            ),
            Dialog::SmartRules => {
                let (title, name, body) = self.smart_dialog();
                named = name;
                (title, body)
            }
            Dialog::EditArtistInfo(..) => (
                i18n::tr("Edit the biography").to_string(),
                column![
                    iced::widget::text_editor(&self.artist_edit).on_action(Message::ArtistEditAction).height(Length::Fixed(size::DIALOG_LIST_H)).padding(space::S).size(ty::BODY).style(editor_style(accent)),
                    row![btn(i18n::tr("SAVE"), true, Message::SaveArtistInfo), way_out(i18n::tr("CANCEL"), Message::CloseDialog)].spacing(space::XS),
                ]
                .spacing(space::M)
                .into(),
            ),
            Dialog::SaveEq => (
                i18n::tr("Save the equalizer profile").to_string(),
                column![
                    self.field(
                        Field::Dialog,
                        text_input(i18n::tr("Profile name"), &self.dialog_input)
                            .on_input(Message::DialogInput)
                            .on_submit(Message::SaveEq)
                            .padding(field_padding())
                            .size(ty::BODY)
                            .line_height(field_line())
                            .style(input_style(accent)),
                    ),
                    row![named_answer(i18n::tr("SAVE"), Message::SaveEq), way_out(i18n::tr("CANCEL"), Message::CloseDialog)].spacing(space::XS),
                ]
                .spacing(space::M)
                .into(),
            ),
            Dialog::SongInfo(name, rows) => {
                let mut facts = column![].spacing(space::XS);
                for (k, v) in rows {
                    facts = facts.push(
                        row![
                            text(k.clone()).size(ty::CAPTION).line_height(line_beside_body()).color(pal().text_secondary).width(Length::Fixed(size::INFO_LABEL_W)),
                            text(v.clone()).size(ty::BODY).width(Length::Fill),
                        ]
                        .spacing(space::S),
                    );
                }
                let mut body = column![container(themed_scroll(facts, accent)).max_height(size::DIALOG_LIST_H)].spacing(space::M);
                // A wrong match can be taken off the song, and brought back.
                if let Some(SongLyrics { there, removed, .. }) = &self.song_info_lyrics {
                    let (there, removed) = (*there, *removed);
                    if removed || there.is_some() {
                        let words = match there {
                            Some(lyricsmarks::Kind::Online) => i18n::tr("Lyrics from LRCLIB. If they belong to another song, take them off this one."),
                            Some(lyricsmarks::Kind::Server) => i18n::tr("Lyrics from your server. Taking them off hides them on this computer; the server keeps them."),
                            None => i18n::tr("You took the lyrics off this song."),
                        };
                        let mut buttons = row![].spacing(space::XS);
                        if there.is_some() {
                            buttons = buttons.push(btn(i18n::tr("REMOVE THESE LYRICS"), false, Message::RemoveSongLyrics));
                        }
                        if removed {
                            buttons = buttons.push(btn(i18n::tr("BRING LYRICS BACK"), false, Message::BringBackSongLyrics));
                        }
                        body = body.push(column![hairline_h(), text(words).size(ty::CAPTION).color(pal().text_secondary), buttons.wrap()].spacing(space::S));
                    }
                }
                (
                    {
                        named = Some(name.clone());
                        named_title(i18n::tr("Info: {}"), name, title_width)
                    },
                    body.into(),
                )
            }
            Dialog::PlaylistImage(id, name) => {
                let chosen = self.image_choice.as_ref().and_then(|p| p.file_name()).and_then(|n| n.to_str()).unwrap_or(i18n::tr("No file chosen")).to_string();
                let apply = primary_button(i18n::tr("APPLY"), accent)
                    .on_press_maybe(self.image_choice.is_some().then_some(Message::ApplyImage));
                let mut buttons = row![apply].spacing(space::XS);
                if self.playlist_images.contains_key(&download::safe_file_stem(id)) {
                    buttons = buttons.push(btn(i18n::tr("REMOVE MY PICTURE"), false, Message::RemoveImage(id.clone())));
                }
                buttons = buttons.push(way_out(i18n::tr("CANCEL"), Message::CloseDialog));
                (
                    i18n::tr("Playlist picture").to_string(),
                    column![
                        text(i18n::trf("Choose a picture for “{}”. Without one, the playlist shows a cover made from its songs.", &[(name).to_string()])).size(ty::BODY),
                        row![btn(i18n::tr("CHOOSE FILE…"), false, Message::PickImage), text(chosen).size(ty::CAPTION).color(pal().text_secondary)]
                            .spacing(space::S)
                            .align_y(Alignment::Center),
                        {
                            let words = if self.image_to_server { i18n::tr("The picture is kept here and uploaded to your server.") } else { i18n::tr("The picture stays on this computer only.") };
                            // A playlist of this device has no copy on a server to give the picture to.
                            let sending: Element<'_, Message> = if vizamba_storage::is_local(id) {
                                text(words).size(ty::CAPTION).color(pal().text_secondary).into()
                            } else {
                                let can = self.server.is_some() && self.can(Feature::PlaylistPictures);
                                self.box_switch(i18n::tr("Also send it to the server"), Some(words), self.image_to_server, can.then_some(Message::UploadToggle(!self.image_to_server)))
                            };
                            sending
                        },
                        buttons,
                    ]
                    .spacing(space::M)
                    .into(),
                )
            }
            Dialog::PictureEditor => (i18n::tr("Your picture").to_string(), self.picture_editor_body()),
            Dialog::PhoneService => (
                i18n::tr("Sign in with your phone").to_string(),
                column![
                    text(i18n::tr("The sign-in goes through your Activity service. Type its address; your phone has to use the same one.")).size(ty::BODY).wrapping(iced::widget::text::Wrapping::Word),
                    self.field(
                        Field::Dialog,
                        text_input(i18n::tr("https://activity.example.com"), &self.dialog_input)
                            .on_input(Message::DialogInput)
                            .on_submit_maybe((!self.dialog_input.trim().is_empty()).then_some(Message::PhoneServiceEntered))
                            .padding(field_padding())
                            .size(ty::BODY)
                            .line_height(field_line())
                            .style(input_style(accent)),
                    ),
                    row![primary_button(i18n::tr("SHOW CODE"), accent).on_press_maybe((!self.dialog_input.trim().is_empty()).then_some(Message::PhoneServiceEntered)), way_out(i18n::tr("CANCEL"), Message::CloseDialog)].spacing(space::XS),
                ]
                .spacing(space::M)
                .into(),
            ),
            Dialog::PhoneLogin => {
                let p = self.phone_login.as_ref();
                let body: Element<'_, Message> = match p.map(|p| &p.state) {
                    Some(PairState::Arrived(login)) => {
                        let mut c = column![
                            self.code_step(ph::DEVICE_MOBILE, i18n::tr("Your phone sent a login. Connect with it?")),
                            self.code_step(ph::PLUGS_CONNECTED, &i18n::trf("{} as {}", &[login.server.clone(), login.user.clone()])),
                        ]
                        .spacing(space::S);
                        // Saying yes takes the place of the login this computer has now.
                        if self.server.is_some() {
                            c = c.push(self.code_step(ph::WARNING, &i18n::trf("This replaces {} as {} on this computer.", &[self.server_url.clone(), self.server_user.clone()])));
                        }
                        if let Some(a) = &login.activity {
                            c = c.push(row![Space::new().width(Length::Fixed(icon_size::M)), text(i18n::trf("Activity service: {}", std::slice::from_ref(a))).size(ty::CAPTION).color(pal().text_secondary).width(Length::Fill)].spacing(space::XS));
                        }
                        c.push(row![btn(i18n::tr("CONNECT"), true, Message::UsePhoneLogin), way_out(i18n::tr("CANCEL"), Message::CloseDialog)].spacing(space::XS)).spacing(space::M).into()
                    }
                    Some(PairState::Failed(words)) => column![
                        self.code_step(ph::WARNING, words),
                        row![btn(i18n::tr("TRY AGAIN"), true, Message::OpenPhoneLogin), btn(i18n::tr("CHANGE ADDRESS"), false, Message::AskPhoneService), way_out(i18n::tr("CLOSE"), Message::CloseDialog)].spacing(space::XS).wrap(),
                    ]
                    .spacing(space::M)
                    .into(),
                    _ => {
                        let steps = column![
                            self.code_step(ph::DEVICE_MOBILE, i18n::tr("On your phone open Vizamba: Profile, the gear, Sign in with a code.")),
                            self.code_step(ph::QR_CODE, i18n::tr("Press “Sign in a computer” and point the camera at this code.")),
                            self.code_step(ph::CHECK_CIRCLE, i18n::tr("Press Send on the phone, then Connect here.")),
                            row![Space::new().width(Length::Fixed(icon_size::M)), text(i18n::tr("Waiting for your phone…")).size(ty::BODY).color(self.accent).width(Length::Fill)].spacing(space::XS),
                        ];
                        column![
                            self.code_panel(p.and_then(|p| p.image.clone()), steps),
                            self.code_note(ph::SHIELD_CHECK, &i18n::trf("The login goes through {} sealed with a key that is only in this code: the service cannot read it.", &[p.map(|p| p.service.clone()).unwrap_or_default()])),
                            way_out(i18n::tr("CANCEL"), Message::CloseDialog),
                        ]
                        .spacing(space::M)
                        .into()
                    }
                };
                (i18n::tr("Sign in with your phone").to_string(), body)
            }
            Dialog::PhoneQr => {
                let on = self.phone_qr.as_ref().is_some_and(|q| q.with_activity);
                // Beside the code with the steps, so the window fits the smallest program window.
                let activity_row: Element<'_, Message> = if self.activity_service.is_empty() {
                    self.box_switch(i18n::tr("Include the Activity service"), Some(i18n::tr("Set the activity service's address in Settings first.")), false, None)
                } else {
                    self.box_switch(i18n::tr("Include the Activity service"), Some(&i18n::trf("Puts {} in the code too.", std::slice::from_ref(&self.activity_service))), on, Message::TogglePhoneQrActivity)
                };
                let steps = column![
                    self.code_step(ph::DEVICE_MOBILE, i18n::tr("Open Vizamba on your phone.")),
                    self.code_step(ph::QR_CODE, i18n::tr("On its first screen press “Scan a code from your computer” and point the camera here.")),
                    self.code_step(ph::CHECK_CIRCLE, i18n::tr("The login is typed in for you: press Connect on the phone.")),
                    // The switch's words start in the steps' words column (the row has an inset of its own).
                    container(activity_row).padding(Padding::ZERO.left(icon_size::M + space::XS - space::S)),
                ];
                (
                    i18n::tr("Set up your phone").to_string(),
                    column![
                        self.code_panel(self.phone_qr.as_ref().and_then(|q| q.image.clone()), steps),
                        self.code_note(ph::WARNING, i18n::tr("The code holds your password. Anyone who sees it can sign in to your server: close this window when you are done and do not share a picture of it.")),
                        btn(i18n::tr("DONE"), true, Message::CloseDialog),
                    ]
                    .spacing(space::M)
                    .into(),
                )
            }
            Dialog::ConfirmDisconnect => {
                let mut what = vec![i18n::tr("Music from this server stops, and its songs leave the queue.").to_string()];
                if self.party.is_some() {
                    what.push(i18n::tr("You leave the party.").to_string());
                }
                what.push(i18n::tr("This computer's copy of the library is removed.").to_string());
                what.push(i18n::tr("Your saved password is deleted from the keyring.").to_string());
                if !self.local_songs.is_empty() {
                    what.push(i18n::tr("Your local music stays.").to_string());
                }
                let mut list = column![].spacing(space::XS);
                for line in what {
                    list = list.push(row![text("•").size(ty::BODY).color(pal().text_secondary), text(line).size(ty::BODY).wrapping(iced::widget::text::Wrapping::Word)].spacing(space::XS));
                }
                (
                    i18n::tr("Disconnect").to_string(),
                    column![
                        text(i18n::trf("Disconnect from {}?", &[self.server_url.clone()])).size(ty::BODY).wrapping(iced::widget::text::Wrapping::Word),
                        list,
                        self.box_switch(i18n::tr("Keep songs kept offline"), Some(i18n::tr("They stay on this computer for when you connect again. Off: they are deleted.")), self.disconnect_keep, Message::ToggleDisconnectKeep),
                        row![btn(i18n::tr("DISCONNECT"), true, Message::Disconnect), way_out(i18n::tr("CANCEL"), Message::CloseDialog)].spacing(space::XS),
                    ]
                    .spacing(space::M)
                    .into(),
                )
            }
            Dialog::TrayHint => (
                i18n::tr("Vizamba stays in the tray").to_string(),
                column![
                    text(i18n::tr("Closing the window keeps the music playing. To quit, use the tray icon’s menu.")).size(ty::BODY).wrapping(iced::widget::text::Wrapping::Word),
                    row![btn(i18n::tr("CLOSE TO TRAY"), true, Message::TrayHintClose), btn(i18n::tr("QUIT"), false, Message::Tray(tray::TrayEvent::Quit)), way_out(i18n::tr("CANCEL"), Message::CloseDialog)].spacing(space::XS).wrap(),
                ]
                .spacing(space::M)
                .into(),
            ),
            Dialog::ExternalLink(url) => (
                i18n::tr("Open a link").to_string(),
                column![
                    text(artist_store::shorten_address(url, artist_store::ADDRESS_SHOWN)).size(ty::BODY).color(pal().text_primary).wrapping(iced::widget::text::Wrapping::Glyph),
                    text(i18n::tr("You are going to leave Vizamba and open this address in your browser.")).size(ty::BODY).color(pal().text_secondary).wrapping(iced::widget::text::Wrapping::Word),
                    row![btn(i18n::tr("OPEN"), true, Message::OpenUrlNow(url.clone())), way_out(i18n::tr("CANCEL"), Message::CloseDialog)].spacing(space::XS),
                ]
                .spacing(space::M)
                .into(),
            ),
            Dialog::ConfirmDelete(id, name) => (
                i18n::tr("Delete playlist").to_string(),
                column![
                    text(i18n::trf("Delete “{}”? The songs stay in your library; the playlist cannot be brought back.", &[(name).to_string()])).size(ty::BODY),
                    row![btn(i18n::tr("DELETE"), true, Message::ConfirmDeletePlaylist(id.clone())), way_out(i18n::tr("CANCEL"), Message::CloseDialog)].spacing(space::XS),
                ]
                .spacing(space::M)
                .into(),
            ),
        };
        let code_dialog = match dialog {
            Dialog::PhoneQr => true,
            Dialog::PhoneLogin => !matches!(self.phone_login.as_ref().map(|p| &p.state), Some(PairState::Arrived(_) | PairState::Failed(_))),
            _ => false,
        };
        let card = container(
            column![
                row![
                    {
                        let heading = container(clip::clip(label(&title).wrapping(iced::widget::text::Wrapping::None))).width(Length::Fill);
                        match &named {
                            Some(name) if !title.contains(name.as_str()) => tip(heading, name),
                            _ => Element::from(heading),
                        }
                    },
                    tip_at(
                        icon_button(ph::X, icon_size::S).style(ghost_button(pal().text_secondary, pal().text_primary)).on_press(Message::CloseDialog),
                        i18n::tr("Close"),
                        iced::widget::tooltip::Position::Bottom,
                    ),
                ]
                .spacing(space::XS)
                .align_y(Alignment::Center),
                hairline_h(),
                body,
            ]
            .spacing(space::M),
        )
        .padding(space::L)
        .width(Length::Fixed(if matches!(dialog, Dialog::SmartRules) { size::DIALOG_FORM_W } else if code_dialog { size::DIALOG_WIDE_W } else { size::DIALOG_W }))
        .style(|_| card_style());
        // The scrim of a dialog on its way out goes with it.
        let seen = leaving.map_or_else(|| self.popup_ease(), |since| 1.0 - motion::ease(motion::Curve::In, motion::gone(since)));
        let scrim = alpha(Color::BLACK, tint::SCRIM * seen);
        let mut backdrop = mouse_area(
            container(Space::new())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style { background: Some(Background::Color(scrim)), ..Default::default() }),
        );
        let card = match leaving {
            None => motion::stay(self.appear(card.into())),
            Some(since) => motion::leave(since, pal().bg_base, veiled(card.into(), Color::TRANSPARENT, Length::Fill, Length::Fill)),
        };
        let mut held = mouse_area(card);
        // The areas stay when it leaves (the same tree), but take nothing.
        if leaving.is_none() {
            backdrop = backdrop.interaction(mouse::Interaction::Idle).on_press(Message::CloseDialog);
            held = held.interaction(mouse::Interaction::Idle).on_press(Message::Noop);
        }
        let centred = container(held)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding { top: if leaving.is_none() { 2.0 * self.popup_rise() } else { 0.0 }, ..Padding::ZERO })
            .align_x(Alignment::Center)
            .align_y(Alignment::Center);
        stack![backdrop, centred].into()
    }

    /// The dialog's place in the stack, and the place under it for what a new dialog has taken over from. Both are there
    /// also when empty, so nothing after them changes its place (and with it its scroll or its typed text).
    pub(super) fn push_dialog<'a>(&'a self, layers: &mut Vec<Element<'a, Message>>) {
        layers.push(match &self.leaving {
            Some((Ghost::Menu { at, items }, since)) if self.leaving_under => self.leaving_menu(*at, items, *since),
            // (Also one that was closed just before a new dialog opened.)
            Some((Ghost::Dialog(d), since)) if self.leaving_under || self.dialog.is_some() => self.dialog_view(d, Some(*since)),
            _ => Space::new().into(),
        });
        layers.push(match (&self.dialog, &self.leaving) {
            (Some(d), _) => {
                self.drew(Ghost::Dialog(d.clone()));
                self.dialog_view(d, None)
            }
            // Where it was, so it keeps what it had (how far a list was scrolled).
            (None, Some((Ghost::Dialog(d), since))) if !self.leaving_under => self.dialog_view(d, Some(*since)),
            _ => Space::new().into(),
        });
    }

    /// The place of a menu that is leaving: above the notices, under any menu or popover that is open now.
    pub(super) fn leaving_menu_layer(&self) -> Element<'_, Message> {
        match &self.leaving {
            Some((Ghost::Menu { at, items }, since)) if !self.leaving_under => self.leaving_menu(*at, items, *since),
            _ => Space::new().into(),
        }
    }

    /// A centred card over a dimmed backdrop; clicking outside closes it.
    pub(super) fn popup_view(&self, popup: Popup) -> Element<'_, Message> {
        let (title, body): (&str, Element<'_, Message>) = match popup {
            Popup::Info => (if self.home_focus { i18n::tr("Focus mode") } else { i18n::tr("Info") }, self.info_card()),
            Popup::Shortcuts => (i18n::tr("Edit mode shortcuts"), self.shortcuts_list()),
            Popup::Widgets => (i18n::tr("New widget"), self.widget_list()),
        };
        let card = container(
            column![
                row![
                    label(title),
                    Space::new().width(Length::Fill),
                    tip_at(
                        icon_button(ph::X, icon_size::S).style(ghost_button(pal().text_secondary, pal().text_primary)).on_press(Message::ClosePopup),
                        i18n::tr("Close"),
                        iced::widget::tooltip::Position::Bottom,
                    ),
                ]
                .align_y(Alignment::Center),
                hairline_h(),
                body,
            ]
            .spacing(space::M),
        )
        .padding(space::L)
        .width(Length::Fixed(if popup == Popup::Widgets { size::WIDGET_COLS as f32 * size::WIDGET_TILE_W + (size::WIDGET_COLS - 1) as f32 * space::M + 2.0 * space::L + space::S + stroke::SCROLLBAR } else { size::DIALOG_WIDE_W }))
        .style(|_| card_style());
        let scrim = alpha(Color::BLACK, tint::SCRIM * self.popup_ease());
        let backdrop = mouse_area(
            container(Space::new())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style { background: Some(Background::Color(scrim)), ..Default::default() }),
        )
        .interaction(mouse::Interaction::Idle) // the sections underneath must not show their hand
        .on_press(Message::ClosePopup);
        let centred = container(mouse_area(self.appear(card.into())).interaction(mouse::Interaction::Idle).on_press(Message::Noop))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding { top: 2.0 * self.popup_rise(), ..Padding::ZERO })
            .align_x(Alignment::Center)
            .align_y(Alignment::Center);
        stack![backdrop, centred].into()
    }

    /// Short list of what the main shortcut kinds do.
    pub(super) fn info_card(&self) -> Element<'_, Message> {
        if self.home_focus {
            let line = |head: &'static str, words: &'static str| {
                row![text(head).size(ty::CAPTION).line_height(line_beside_body()).font(body_bold()).color(pal().text_primary).width(Length::FillPortion(2)), text(words).size(ty::BODY).width(Length::FillPortion(3))]
            };
            return column![
                label(i18n::tr("Focus mode")),
                line(i18n::tr("Drag"), i18n::tr("Move a widget up or down; the others make room.")),
                line(i18n::tr("Lock"), i18n::tr("Keeps a widget in its place; the others move around it.")),
                line("X", i18n::tr("Removes a widget. It stays in the list below, to add back.")),
                line(i18n::tr("Right click"), i18n::tr("Opens the same actions as a menu, and Reset widgets to default.")),
                text(i18n::tr("Esc or DONE leaves focus mode.")).size(ty::CAPTION).color(pal().text_secondary),
            ]
            .spacing(space::S)
            .into();
        }
        let mut col = column![label(i18n::tr("Defaults"))].spacing(space::S);
        for g in GROUPS.iter().take(4) {
            col = col.push(row![
                text(self.keymap.summary(g)).size(ty::CAPTION).line_height(line_beside_body()).font(body_bold()).color(pal().text_primary).width(Length::FillPortion(2)),
                text(i18n::tr(g.blurb)).size(ty::BODY).width(Length::FillPortion(3)),
            ]);
        }
        // What the quick tip said the first time, kept here.
        col.push(text(i18n::tr(TIP_STACK)).size(ty::CAPTION).color(pal().text_secondary)).push(text(i18n::tr(TIP_MOVE)).size(ty::CAPTION).color(pal().text_secondary)).into()
    }

    /// Shortcuts grouped by kind; each group opens to show its keys.
    pub(super) fn shortcuts_list(&self) -> Element<'_, Message> {
        let mut list = column![].spacing(space::XS);
        for (i, g) in GROUPS.iter().enumerate() {
            // Playback keys are not part of editing the layout; they live elsewhere (Settings, later).
            if g.actions.iter().all(|a| a.context() == keymap::Context::Playback) {
                continue;
            }
            let open = self.open_groups.contains(&i);
            list = list.push(
                button(
                    row![
                        text(i18n::tr(g.title)).size(ty::BODY).font(body_bold()).width(Length::FillPortion(2)),
                        text(self.keymap.summary(g)).size(ty::CAPTION).color(pal().text_secondary).width(Length::FillPortion(3)),
                        icon(if open { ph::CARET_DOWN } else { ph::caret_end() }, icon_size::S).color(pal().text_secondary),
                    ]
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([space::S, space::M])
                .style(row_button(self.accent, open))
                .on_press(Message::ToggleGroup(i)),
            );
            if open {
                let mut detail = column![text(i18n::tr(g.blurb)).size(ty::CAPTION).color(pal().text_secondary)].spacing(space::XS).padding([space::XXS, space::M]);
                for a in g.actions {
                    let keys = self.keymap.bindings_for(*a).iter().map(|b| b.label()).collect::<Vec<_>>().join("   ");
                    detail = detail.push(row![
                        text(i18n::tr(a.label())).size(ty::CAPTION).width(Length::FillPortion(3)),
                        text(keys).size(ty::CAPTION).color(pal().text_secondary).width(Length::FillPortion(2)),
                    ]);
                }
                list = list.push(detail);
            }
        }
        column![
            container(
                themed_scroll(container(list).padding(Padding { right: space::S, ..Padding::ZERO }), self.accent),
            )
            .height(Length::Fixed(size::DIALOG_LIST_H)),
            text(i18n::tr("Change them, or add more, in Settings > Shortcuts.")).size(ty::CAPTION).color(pal().text_secondary),
            text_button(i18n::tr("OPEN IN SETTINGS"), self.accent, false)
                .on_press(Message::OpenShortcutSettings),
        ]
        .spacing(space::S)
        .into()
    }

    /// Everything that can be added to the layout (the widgets not on screen), as a grid of cards, each with a small
    /// example picture drawn with placeholders.
    pub(super) fn widget_list(&self) -> Element<'_, Message> {
        let missing: Vec<Item> = Item::ALL.into_iter().filter(|i| !self.layout.has(*i)).collect();
        if missing.is_empty() {
            return text(i18n::tr("Every widget is already on screen.")).size(ty::BODY).color(pal().text_secondary).into();
        }
        let mut grid = column![].spacing(space::M);
        for chunk in missing.chunks(size::WIDGET_COLS) {
            let mut line = row![].spacing(space::M);
            for item in chunk {
                let card = column![
                    veil::veil(self.widget_preview(*item), alpha(self.accent, tint::HOVER)),
                    text(item.name()).size(ty::BODY).font(body_bold()).color(pal().text_primary),
                ]
                .spacing(space::XS)
                .width(Length::Fixed(size::WIDGET_TILE_W));
                line = line.push(tip(button(card).padding(0.0).style(bare_button(pal().text_primary, pal().text_primary)).on_press(Message::AddWidget(*item)), &i18n::trf("Add the {} widget", &[item.name().to_string()])));
            }
            grid = grid.push(line);
        }
        // The picture of the last row's missing cards is not needed; the grid keeps its columns.
        themed_scroll(container(grid).padding(Padding { right: space::S, ..Padding::ZERO }), self.accent).height(Length::Fixed(2.0 * (size::WIDGET_PREVIEW_H + size::TARGET) + space::M)).into()
    }

    /// A small wireframe of a widget: placeholders for pictures and text, the accent where the real one uses it.
    pub(super) fn widget_preview(&self, item: Item) -> Element<'_, Message> {
        let accent = self.accent;
        let rect = |w: Length, h: f32, c: Color| -> Element<'_, Message> { container(Space::new()).width(w).height(Length::Fixed(h)).style(move |_| container::Style { background: Some(Background::Color(c)), ..Default::default() }).into() };
        let text_bar = |w: Length| rect(w, space::XS, pal().track);
        let cover = |c: Color| rect(Length::Fixed(space::L), space::L, c);
        fn row_of<'a>(lead: Element<'a, Message>, lines: Vec<Element<'a, Message>>) -> Element<'a, Message> {
            row![lead, column(lines).spacing(space::XXS).width(Length::Fill)].spacing(space::XS).align_y(Alignment::Center).into()
        }
        let body: Element<'_, Message> = match item {
            Item::Sidebar => {
                let mut c = column![].spacing(space::XS);
                for i in 0..5 {
                    c = c.push(row![rect(Length::Fixed(space::M), space::M, if i == 0 { accent } else { pal().placeholder }), text_bar(Length::FillPortion(if i % 2 == 0 { 3 } else { 2 }))].spacing(space::XS).align_y(Alignment::Center));
                }
                c.into()
            }
            Item::Middle => column![
                text_bar(Length::Fixed(space::XXL)),
                row![rect(Length::Fill, space::XL + space::M, pal().placeholder), rect(Length::Fill, space::XL + space::M, pal().placeholder)].spacing(space::XS),
                row![rect(Length::Fill, space::M, pal().track), rect(Length::Fill, space::M, pal().track)].spacing(space::XS),
            ]
            .spacing(space::XS)
            .into(),
            Item::Queue => {
                let mut c = column![].spacing(space::XS);
                for i in 0..3 {
                    c = c.push(row_of(cover(if i == 1 { accent } else { pal().placeholder }), vec![text_bar(Length::FillPortion(3)), rect(Length::FillPortion(2), space::XS, pal().placeholder)]));
                }
                c.into()
            }
            Item::Lyrics => column![
                container(text_bar(Length::Fixed(space::XXL + space::XL))).center_x(Length::Fill),
                container(rect(Length::Fixed(space::XXL + space::XL + space::M), space::XS, accent)).center_x(Length::Fill),
                container(text_bar(Length::Fixed(space::XXL + space::L))).center_x(Length::Fill),
                container(text_bar(Length::Fixed(space::XXL))).center_x(Length::Fill),
            ]
            .spacing(space::S)
            .into(),
            Item::Visualizer => {
                let mut r = row![].spacing(space::XXS).align_y(Alignment::End).height(Length::Fill);
                for h in [3.0, 5.0, 7.0, 4.0, 8.0, 6.0, 3.0, 5.0, 7.0, 4.0, 6.0, 3.0] {
                    r = r.push(rect(Length::Fill, h * space::XS, accent));
                }
                r.into()
            }
            Item::Equalizer => {
                let mut r = row![].spacing(space::S).align_y(Alignment::Center);
                for (i, up) in [0.0, 2.0, 1.0, 3.0, 1.0, 2.0].into_iter().enumerate() {
                    r = r.push(container(column![Space::new().height(Length::Fixed(up * space::XS)), rect(Length::Fixed(space::S), space::XS, if i % 2 == 0 { accent } else { pal().text_secondary })]).width(Length::Fill).center_x(Length::Fill).height(Length::Fixed(5.0 * space::XS)).style(move |_| container::Style { background: None, ..Default::default() }));
                }
                r.into()
            }
            Item::Chat => column![
                row![rect(Length::Fixed(space::M), space::M, pal().placeholder), rect(Length::Fixed(space::XXL + space::L), space::M, pal().bg_hover)].spacing(space::XS),
                row![Space::new().width(Length::Fill), rect(Length::Fixed(space::XXL + space::M), space::M, alpha_over(pal().bg_base, accent, tint::HOVER * 2.0))],
                row![rect(Length::Fixed(space::M), space::M, pal().placeholder), rect(Length::Fixed(space::XXL), space::M, pal().bg_hover)].spacing(space::XS),
                Space::new().height(Length::Fill),
                rect(Length::Fill, space::M, pal().bg_field),
            ]
            .spacing(space::XS)
            .into(),
            Item::Bar => column![
                Space::new().height(Length::Fill),
                row![cover(pal().placeholder), column![text_bar(Length::Fill), rect(Length::Fixed(space::L), space::XS, pal().placeholder)].spacing(space::XXS).width(Length::Fill), rect(Length::Fixed(space::M), space::M, pal().text_secondary), rect(Length::Fixed(space::M), space::M, accent), rect(Length::Fixed(space::M), space::M, pal().text_secondary)].spacing(space::XS).align_y(Alignment::Center),
                rect(Length::Fill, stroke::SEEK_BAR, pal().track),
                Space::new().height(Length::Fill),
            ]
            .spacing(space::XS)
            .into(),
        };
        container(body)
            .padding(space::S)
            .width(Length::Fixed(size::WIDGET_TILE_W))
            .height(Length::Fixed(size::WIDGET_PREVIEW_H))
            .clip(true)
            .style(|_| container::Style { background: Some(Background::Color(pal().bg_raised)), border: iced::Border { color: pal().border_strong, width: stroke::HAIRLINE, radius: 0.0.into() }, ..Default::default() })
            .into()
    }
}
