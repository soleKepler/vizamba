//! Messages that edit what is on screen: Edit Mode, popups, notices and hovering.

use super::*;

impl App {
    pub(super) fn on_edit(&mut self, msg: Message) {
        match msg {
            Message::Noop => {}
            Message::Devices(msg) => self.devices_update(msg),
            Message::Cast(msg) => self.cast_update(msg),
            Message::StartSplit(host) => {
                if self.drag.is_none() && self.press.is_none() && self.resizing.is_none() && self.bar_span.is_none() {
                    self.split_drag = Some(host);
                }
            }
            Message::SwapStack(item) => {
                self.panel_menu = None;
                self.change_layout(item, |l| l.swap_stack(item));
            }
            Message::Unstack(item) => {
                self.panel_menu = None;
                self.change_layout(item, |l| l.unstack(item));
            }
            Message::SetVisualizer(kind) => self.viz_kind = kind,
            Message::ToggleEdit => {
                self.edit = !self.edit;
                // The quick tip had its one time: from now on it stands under INFO only.
                self.edit_tip_seen |= !self.edit;
                // Menus and drags of the other mode do not survive the switch.
                self.panel_menu = None;
                self.home_menu = None;
                self.song_menu = None;
                self.home_drag = None;
                // Edit Mode and focus mode are separate: switching either way ends the focus mode,
                // and each Edit Mode session has its own history.
                self.home_focus = false;
                self.layout_undo.clear();
                self.layout_redo.clear();
                self.layout_checkpoint = self.layout.clone();
                self.qdrag = None;
                self.qpress = None;
                self.qanim = None;
                self.qzone = None;
                self.popup = None;
                self.layout.top_inset = if self.edit { EDIT_BAR_H } else { 0.0 };
                self.anim = None;
                self.zone = None;
                self.press = None;
                self.drag = None;
                self.selected = None;
            }
            Message::Grab(item) => {
                // (In focus mode the panels stay where they are.)
                if self.edit && !self.home_focus {
                    self.selected = Some(item);
                    // A pinned panel is selected but cannot be picked up.
                    if !self.layout.is_pinned(item) {
                        self.press = Some((item, self.cursor));
                    }
                }
            }
            Message::PanelMenu(item) => {
                if self.edit {
                    if self.home_focus {
                        // Only the focus mode's own way out is offered while it is on.
                        self.panel_menu = Some((item, self.cursor));
                        return;
                    }
                    self.selected = Some(item);
                    self.panel_menu = Some((item, self.cursor));
                }
            }
            Message::ClosePanelMenu => self.panel_menu = None,
            Message::Undo | Message::Redo => {
                if !self.edit {
                    return;
                }
                let undo = matches!(msg, Message::Undo);
                let (from, to) = if undo { (&mut self.layout_undo, &mut self.layout_redo) } else { (&mut self.layout_redo, &mut self.layout_undo) };
                let Some(target) = from.pop() else { return };
                to.push(self.layout.clone());
                self.selected = None;
                self.change_layout(Item::Middle, |l| {
                    *l = Layout { top_inset: l.top_inset, bar_strip: l.bar_strip, ..target };
                    true
                });
                self.layout_checkpoint = self.layout.clone();
            }
            Message::MenuChoose(inner) => {
                self.home_menu = None;
                self.panel_menu = None;
                self.song_menu = None;
                self.link_menu = None;
                self.update_inner(*inner);
            }
            Message::PanelPin(item) => {
                self.panel_menu = None;
                self.change_layout(item, |l| l.toggle_pin(item));
            }
            Message::ToggleEat(item) => self.change_layout(item, |l| l.toggle_eat(item)),
            Message::StartBarSpan(dir) => self.bar_span = Some(dir),
            Message::OpenPopup(p) => self.popup = Some(p),
            Message::ClosePopup => self.popup = None,
            Message::ToggleGroup(g) => {
                if let Some(k) = self.open_groups.iter().position(|x| *x == g) {
                    self.open_groups.remove(k);
                } else {
                    self.open_groups.push(g);
                }
            }
            Message::Delete(item) => {
                self.panel_menu = None;
                if self.selected == Some(item) {
                    self.selected = None;
                }
                let before = self.layout.clone();
                self.change_layout(item, |l| l.remove(item));
                if !self.layout.same_arrangement(&before) {
                    self.notify_undo(i18n::trf("Deleted “{}”.", &[item.name().to_string()]), UndoAction::Layout(Box::new(before)));
                }
            }
            Message::AddWidget(item) => {
                // The page keeps its minimum width: a widget that would squeeze it is not added.
                if !self.page_keeps_room_for(item) {
                    self.notify(i18n::tr("There is no room for it. Make the window wider, or delete or narrow another widget first."));
                    return;
                }
                // Closed only now: a widget there is no room for leaves the choice open.
                self.popup = None;
                self.selected = Some(item);
                self.change_layout(item, |l| l.add(item));
            }
            Message::ResetLayout => {
                // The default layout replaces everything, also what was put away for lack of room.
                self.parked = None;
                self.panel_menu = None;
                self.selected = None;
                let before = self.layout.clone();
                self.change_layout(Item::Middle, |l| l.reset());
                if !self.layout.same_arrangement(&before) {
                    self.notify_undo(i18n::tr("The layout is back to its default."), UndoAction::Layout(Box::new(before)));
                }
            }
            Message::BarShrink(dir) => self.change_layout(Item::Bar, |l| l.bar_shrink(dir)),
            Message::ApplyEdit => {
                if self.popup.take().is_some() {
                    return;
                }
                if self.edit && self.drag.is_none() && self.press.is_none() && self.resizing.is_none() && self.bar_span.is_none() {
                    self.update_inner(Message::ToggleEdit);
                }
            }
            Message::BarEat(dir) => self.change_layout(Item::Bar, |l| l.bar_extend(dir)),
            Message::StartResize(item) => {
                let start = if item == Item::Bar { self.layout.bar_h } else { self.layout.fixed_width(item).unwrap_or(0.0) };
                self.resizing = Some((item, start));
            }
            _ => debug_assert!(false, "routed to the wrong place"),
        }
    }

    pub(super) fn on_hover(&mut self, msg: Message) {
        match msg {
            Message::EditArtistInfo => {
                if let Some((id, info)) = &self.artist_info {
                    self.artist_edit = iced::widget::text_editor::Content::with_text(&info.text);
                    self.dialog = Some(Dialog::EditArtistInfo(id.clone(), Box::new(info.clone())));
                }
            }
            Message::ArtistEditAction(action) => self.artist_edit.perform(action),
            Message::SaveArtistInfo => {
                if let Some(Dialog::EditArtistInfo(id, info)) = self.dialog.clone() {
                    let text = self.artist_edit.text().trim().to_string();
                    if text.is_empty() {
                        self.notify(i18n::tr("The biography cannot be empty."));
                        return;
                    }
                    let edited = artist_store::Info { text, edited: true, ..*info };
                    match artist_store::save(&self.artist_dir, &id, &edited, None) {
                        Ok(()) => {
                            // Another artist's page may be open by now: theirs stays.
                            if self.artist_info.as_ref().is_some_and(|(shown, _)| *shown == id) {
                                self.artist_info = Some((id, edited));
                            }
                            self.dialog = None;
                            self.notify(i18n::tr("Saved your changes to the biography."));
                        }
                        Err(e) => self.notify_error(i18n::trf("Could not save the biography: {}", &[(e).to_string()]), &e),
                    }
                }
            }
            Message::CopyErrorLog => {
                if let Some(log) = self.notice_log.clone() {
                    self.notice_copied = true;
                    self.tasks.push(iced::clipboard::write(log));
                }
            }
            Message::HoverSong(id) => self.hover_song = id,
            // Leaving a row only counts when it is still the one that was entered last (moving up the list enters the
            // next row before the old one reports leaving).
            Message::HoverSongOff(id) => {
                if self.hover_song.as_deref() == Some(id.as_str()) {
                    self.hover_song = None;
                }
            }
            Message::HoverPlaylist(target) => self.hover_playlist = target,
            Message::HoverPins(on) => self.hover_pins = on,
            Message::HoverPin(i) => self.hover_pin = i,
            Message::TogglePins => {
                self.pins_open = !self.pins_open;
                self.pins_shut = (!self.pins_open && self.animations).then(Instant::now);
            }
            Message::PinAlbumOf(song) => {
                let album = self.library.as_ref().and_then(|l| l.song(&song)).and_then(|s| s.album_id.clone().zip(s.album.clone()));
                match album {
                    Some((id, name)) if is_pinned(&self.pinned, sm::PinKind::Album, &id) => self.notify(i18n::trf("“{}” is already pinned.", &[name])),
                    Some((id, name)) => self.update_inner(Message::TogglePin(sm::PinKind::Album, id, name)),
                    None => self.notify(i18n::tr("This song has no album to pin.")),
                }
            }
            Message::GlobalPress => {
                // A press anywhere but on the volume control applies what was typed in its percentage.
                if self.volume_edit.is_some() && !self.volume_hover && self.link_menu.is_none() {
                    self.apply_volume_edit();
                }
                // A click on the page outside the shortcut's popup closes it (unless it was switched off, or something else is open).
                if self.dock_open && self.dock_close_outside && !self.other_overlay_open() {
                    if let Some(geo) = self.dock_geo() {
                        let on_page = self.middle_rect().is_some_and(|r| r.contains(self.cursor));
                        if on_page && !geo.pop.contains(self.cursor) && !geo.bar.contains(self.cursor) {
                            self.dock_open = false;
                        }
                    }
                }
                if self.hover_song.is_some() && !self.edit && self.dialog.is_none() && self.popup.is_none() && self.qpress.is_none() && self.press.is_none() && self.song_drag.is_none() && self.carousel_press.is_none() {
                    self.song_press = self.hover_song.clone().map(|id| (id, self.cursor));
                    // The pointer is on a song, so on nothing that takes a dropped one: a target that left the screen
                    // under the pointer never said so.
                    self.hover_playlist = None;
                    self.hover_pins = false;
                }
                if self.hover_pin.is_some() && !self.edit && self.dialog.is_none() && self.popup.is_none() && self.qpress.is_none() && self.press.is_none() && self.song_drag.is_none() && self.carousel_press.is_none() {
                    self.pin_press = self.hover_pin.map(|i| (i, self.cursor));
                }
            }
            _ => debug_assert!(false, "routed to the wrong place"),
        }
    }

    pub(super) fn on_notices(&mut self, msg: Message) {
        match msg {
            Message::SetAvoidPlay(i) => self.avoid_play = i.min(2),
            Message::SetAvoidRemove(i) => self.avoid_remove = i.min(2),
            Message::ToggleAvoidSearch => self.avoid_search = !self.avoid_search,
            Message::ToggleAvoidSearchNote => self.avoid_search_note = !self.avoid_search_note,
            Message::OpenAvoidedSettings => self.open_settings(SettingsCategory::Avoided, None),
            Message::OpenServerSettings => self.open_settings(SettingsCategory::Server, None),
            Message::OpenActivitySettings => self.open_settings(SettingsCategory::Online, Some(prefs_view::Sub::Activity)),
            Message::AvoidedFilter(q) => self.avoided_filter = q,
            Message::UndoNotice => {
                let Some(action) = self.notice_undo.take() else { return };
                self.notice = None;
                self.undoing = true;
                match action {
                    UndoAction::Avoid(item) => self.update_inner(Message::ToggleAvoid(item)),
                    UndoAction::ClearedNotes(back) => {
                        self.notes_cleared.retain(|n| !back.contains(n));
                        self.sync_notes();
                        self.notes_unread = false;
                        self.notes_open = true;
                    }
                    UndoAction::Block(name, followed) => self.set_blocked(name, false, followed),
                    UndoAction::Output(id, output) => {
                        self.prefs.outputs.insert(id, *output);
                    }
                    UndoAction::OwnTheme(at, theme) => {
                        let at = at.min(self.own_themes.len());
                        self.own_themes.insert(at, *theme);
                        if self.own_applied >= at {
                            self.own_applied += 1;
                        }
                        if self.own_index >= at {
                            self.own_index += 1;
                        }
                        self.update_inner(Message::Theme(themes_view::Msg::Own(at)));
                    }
                    UndoAction::PartySuggestions(back) => {
                        let ids: Vec<String> = back.iter().map(|s| s.song.id.clone()).collect();
                        self.party_engine.suggestions.answers.retain(|a| !ids.contains(&a.song.id));
                        self.party_engine.suggestions.open = back;
                    }
                    UndoAction::Defaults(group, before) => self.apply_group(group, &before),
                    UndoAction::AllSettings(before) => self.put_settings(*before),
                    UndoAction::Keymap(before) => self.keymap = *before,
                    UndoAction::ShortcutRemoved(action, i, binding) => {
                        if let Err(other) = self.keymap.restore(action, i, binding.clone()) {
                            let words = [binding.label(), i18n::tr(other.label()).to_string(), i18n::tr(action.label()).to_string()];
                            self.notify(i18n::trf("{} is already used by “{}”, so “{}” did not get it.", &words));
                        }
                    }
                    UndoAction::Pin(kind, id, name) => self.update_inner(Message::TogglePin(kind, id, name)),
                    UndoAction::Favourite(song) => self.update_inner(Message::ToggleFavouriteOf(song)),
                    UndoAction::Zoom(z) => self.set_zoom(z),
                    UndoAction::Layout(l) => self.layout = *l,
                    UndoAction::Home(before) => self.home_layout = *before,
                    UndoAction::Handover(before) => self.undo_handover(before.0, before.1),
                    UndoAction::PlaylistSong(pid, song, name) => self.update_inner(Message::AddToPlaylist(pid, song, name)),
                    UndoAction::LocalPlaylist(list) => {
                        if self.save_local_list(&list) {
                            self.notify(i18n::trf("The playlist “{}” is back.", &[list.playlist.name.clone()]));
                        }
                    }
                    UndoAction::Playlist(name, songs) => {
                        if let Some(client) = self.server.clone() {
                            self.spawn(async move {
                                let done = async {
                                    client.create_playlist(&name, &songs).await.map_err(|e| e.to_string())?;
                                    client.playlists().await.map_err(|e| e.to_string())
                                }
                                .await;
                                let note = if done.is_ok() { i18n::trf("The playlist “{}” is back.", &[(name).to_string()]) } else { i18n::tr("Could not bring the playlist back.").to_string() };
                                Message::PlaylistsChanged(done, note)
                            });
                        }
                    }
                    UndoAction::Offline(id, name) => self.update_inner(Message::ToggleOffline(id, name)),
                    UndoAction::OfflineSong(song) => self.update_inner(Message::ToggleOfflineSong(song)),
                    UndoAction::Rating(song, stars) => self.update_inner(Message::SetRating(song, stars)),
                    UndoAction::Share(id) => self.update_inner(Message::Discover(discover_view::Msg::Unshare(id))),
                    UndoAction::EqSliders(before) => {
                        (self.eq_gains, self.eq_chosen, self.eq_on) = *before;
                        self.apply_eq();
                    }
                    UndoAction::EqProfile(p) => {
                        let name = p.name.clone();
                        if !self.eq_profiles.iter().any(|q| q.name == name) {
                            self.eq_profiles.push(p);
                        }
                        self.eq_chosen = Some(name.clone());
                        self.notify(i18n::trf("The profile “{}” is back.", &[(name).to_string()]));
                    }
                    UndoAction::Queue(back) => {
                        let (snapshot, current_went, playing) = *back;
                        let n = snapshot.entries.len().saturating_sub(self.queue.len());
                        if current_went {
                            // The song that played comes back and plays on from where it was.
                            self.undo_handover(snapshot, playing);
                        } else {
                            let keep = self.queue.current();
                            let mut queue = Queue::from_snapshot(&snapshot);
                            queue.keep_ids_after(&self.queue);
                            queue.repeat = self.queue.repeat;
                            if let Some(id) = keep {
                                queue.set_current(id);
                            }
                            self.queue = queue;
                            self.apply_known_loudness();
                            self.request_covers();
                            self.preload_next();
                        }
                        self.notify(i18n::trf("{} back in the queue.", &[count(n, "song")]));
                    }
                    UndoAction::LyricOptions(set) => {
                        (self.lyric_size, self.lyric_gap, self.lyric_line_height, self.lyric_bold, self.lyric_jump_plays, self.lyric_karaoke, self.lyric_full_queue, self.lyric_queue_left, self.karaoke_dsp) = set;
                        if let Some(id) = self.queue.current() {
                            self.ensure_track(id);
                        }
                        self.notify(i18n::tr("Lyric options are back as they were."));
                    }
                }
                self.undoing = false;
            }
            Message::NoticeHover(on) => {
                self.notice_hover = on;
                if !on {
                    if let Some((_, at)) = &mut self.notice {
                        *at = now_ms();
                    }
                }
            }
            Message::ChoiceFirst => match self.choice.take() {
                Some(Choice::IncludeLocal) => self.set_local_included(true),
                Some(Choice::Mixes) => self.mixes_update(mixes_view::Msg::Share(true)),
                Some(Choice::StopMixes) => self.mixes_update(mixes_view::Msg::Share(false)),
                Some(Choice::LeaveAsDj { .. }) => self.update_inner(Message::PartyLeaveNow),
                Some(Choice::SwitchParty { id, .. }) => {
                    // Only while the invitation still stands: leaving first and then finding it gone would strand the user.
                    if !self.party_invites.iter().any(|i| i.party_id == id) {
                        self.notify(i18n::tr("That invitation is no longer open."));
                        return;
                    }
                    self.party_invites.retain(|i| i.party_id != id);
                    // In this order, in one go: the service takes no one who is still in a party with others.
                    self.party_call(move |c| Box::pin(async move { c.party_leave().await?; c.party_accept(id).await }));
                }
                Some(Choice::PlayAvoided { songs, start, source, .. }) => self.play_songs_now(songs, start, source),
                Some(Choice::MoveCache(to)) => self.move_cache(to, false),
                Some(Choice::RemoveAllOffline(_)) => self.remove_all_offline(),
                Some(Choice::ResetAll) => self.reset_all(),
                Some(Choice::RemoveAvoided { ids, .. }) => {
                    let still: Vec<u64> = ids
                        .into_iter()
                        .filter(|id| {
                            self.queue
                                .meta(*id)
                                .and_then(|m| m.id.as_deref())
                                .and_then(|sid| self.library.as_ref().and_then(|l| l.song(sid)))
                                .is_some_and(|s| self.avoided.song(s))
                        })
                        .collect();
                    if !still.is_empty() {
                        self.remove_from_queue(still);
                    }
                }
                None => {}
            },
            Message::ChoiceSecond => match self.choice.take() {
                Some(Choice::IncludeLocal) => self.set_local_included(false),
                Some(Choice::Mixes) => self.mixes_answered(),
                Some(Choice::PlayAvoided { songs, start, source, .. }) => self.play_without_avoided(songs, start, source),
                Some(Choice::MoveCache(to)) => self.move_cache(to, true),
                _ => {}
            },
            Message::ToggleAvoid(item) => {
                self.song_menu = None;
                let name = item.name.clone();
                let again = item.clone();
                if self.avoided.toggle(item) {
                    self.notify_undo(i18n::trf("Avoiding “{}”: it will not be suggested.", &[(name).to_string()]), UndoAction::Avoid(again));
                    self.after_avoiding(&name);
                } else {
                    if matches!(self.choice, Some(Choice::RemoveAvoided { .. })) {
                        self.choice = None;
                    }
                    self.notify_undo(i18n::trf("No longer avoiding “{}”.", &[(name).to_string()]), UndoAction::Avoid(again));
                }
                self.refresh_home();
            }
            Message::ResetLyricOptions => {
                let was: LyricSet = (self.lyric_size, self.lyric_gap, self.lyric_line_height, self.lyric_bold, self.lyric_jump_plays, self.lyric_karaoke, self.lyric_full_queue, self.lyric_queue_left, self.karaoke_dsp);
                self.notify_undo(i18n::tr("Lyric options are back to the default."), UndoAction::LyricOptions(was));
                (self.lyric_size, self.lyric_gap, self.lyric_line_height, self.lyric_bold, self.lyric_jump_plays, self.lyric_karaoke, self.lyric_full_queue, self.lyric_queue_left, self.karaoke_dsp) =
                    (1, 1, 1, false, true, true, was.6, was.7, true);
                if let Some(id) = self.queue.current() {
                    self.ensure_track(id);
                }
                self.fq_detached = false;
                self.follow_full_queue(true);
            }
            _ => debug_assert!(false, "routed to the wrong place"),
        }
    }
}
