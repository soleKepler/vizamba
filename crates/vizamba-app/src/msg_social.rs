//! Messages about the Activity service: presence, suggestions, party, profiles and the widget shortcut.

use super::*;

impl App {
    /// Block someone, or take the block off. `follow_again` also follows them again (the block's Undo): in the same
    /// request, after the unblock, because the service refuses to follow someone who is blocked.
    pub(super) fn set_blocked(&mut self, name: String, on: bool, follow_again: bool) {
        if on {
            let new = !self.activity_blocked.contains(&name);
            if new {
                self.activity_blocked.push(name.clone());
            }
            let followed = self.activity_following.remove(&name);
            self.activity.retain(|n| n.username != name);
            self.chat.retain(|m| m.from != name);
            let words = i18n::trf("Blocked {}.", &[name.clone()]);
            if new {
                self.notify_undo(words, UndoAction::Block(name.clone(), followed));
            } else {
                self.notify(words);
            }
        } else {
            self.activity_blocked.retain(|n| *n != name);
            if follow_again {
                self.activity_following.insert(name.clone());
            }
            self.notify(i18n::trf("Unblocked {}.", &[name.clone()]));
            // Look again at once, so they show up in the activity list and the suggestions without waiting.
            self.activity_ms = 0;
            self.chat_ms = 0;
        }
        if let (Some(service), Some(client)) = (self.activity_client.clone(), self.server.clone()) {
            let auth = client.auth_for_service();
            self.spawn(async move {
                Message::SocialDone(
                    service_call(service, auth, move |c| {
                        let n = name.clone();
                        Box::pin(async move {
                            c.block(&n, on).await?;
                            if follow_again {
                                c.follow(&n, true).await?;
                            }
                            Ok(())
                        })
                    })
                    .await,
                )
            });
        }
        self.activity_social_ms = 0;
    }

    pub(super) fn on_social(&mut self, msg: Message) {
        match msg {
            Message::DismissNotice => {
                // An invitation dismissed here is not declined: it waits in the Party widget until it runs out.
                self.notice_invite = None;
                self.notice_sync = None;
                self.notice = None;
                self.notice_leave = None;
                self.notice_log = None;
                self.notice_copied = false;
                self.notice_undo = None;
                self.notice_hover = false;
            }
            Message::ToggleShareActivity => {
                self.share_activity = !self.share_activity;
                self.share_telling.switched(self.share_activity);
                self.activity_ms = 0;
                if !self.share_activity {
                    self.activity.clear();
                    self.activity_heard = false;
                    self.activity_error = None;
                }
            }
            Message::ActivityLoaded(url, result) => {
                self.activity_busy = false;
                self.apply_activity(url, result);
            }
            Message::ActivityServiceLoaded(url, result) => match result {
                Ok(entries) => {
                    self.activity_busy = false;
                    self.activity_note = i18n::tr("Connected to the activity service.").to_string();
                    self.activity_note_ok = true;
                    let now = now_ms();
                    self.activity_progress = entries
                        .iter()
                        .map(|e| {
                            // The update is as old as its heart-beat; the song has moved on by that much since.
                            let age = now.saturating_sub(e.updated_at_ms).min(90_000);
                            let playing = e.state == vizamba_core::activity::State::Playing;
                            (e.user.clone(), ActivityProgress { position_ms: e.position_ms + if playing { age } else { 0 }, at_ms: now, duration_ms: e.duration_ms, playing })
                        })
                        .collect();
                    let leader = self.party.as_ref().map(|p| p.leader.clone());
                    self.party_leader_entry = leader.and_then(|l| entries.iter().find(|e| e.user == l).cloned()).map(|e| (e, now));
                    let list: Vec<_> = entries.into_iter().filter_map(|e| self.entry_as_now_playing(e)).collect();
                    self.apply_activity(url, Ok(list));
                    self.party_sync();
                }
                Err(e) => {
                    // The service is optional: say what went wrong and use the server's own list meanwhile.
                    self.activity_note = i18n::trf("The activity service could not be used: {}", &[e]);
                    if let (Some(client), true) = (self.server.clone(), url == self.server_url) {
                        self.spawn(async move { Message::ActivityLoaded(url, client.now_playing().await.map_err(|e| e.to_string())) });
                    } else {
                        self.activity_busy = false;
                    }
                }
            },
            Message::ActivityPushed(result) => {
                self.activity_push_busy = false;
                match result {
                    Ok(()) => {}
                    Err(e) => {
                        self.activity_pushed = None;
                        self.activity_note = i18n::trf("The activity service could not be used: {}", &[e]);
                    }
                }
            }
            Message::ActivityServiceInput(v) => {
                // A pasted http:// address to somewhere outside the own network becomes https:// at once.
                self.activity_input = if v.trim().to_ascii_lowercase().starts_with("http://") && vizamba_core::net::is_exposed_plain_http(v.trim()) { format!("https://{}", &v.trim()[7..]) } else { v };
            }
            Message::ToggleOnlyFollowing => self.activity_only_following = !self.activity_only_following,
            Message::FollowUser(name, on) => {
                if on {
                    self.activity_following.insert(name.clone());
                } else {
                    self.activity_following.remove(&name);
                }
                if let (Some(service), Some(client)) = (self.activity_client.clone(), self.server.clone()) {
                    let auth = client.auth_for_service();
                    self.spawn(async move { Message::SocialDone(service_call(service, auth, move |c| { let n = name.clone(); Box::pin(async move { c.follow(&n, on).await }) }).await) });
                }
            }
            Message::BlockUser(name, true) if name.eq_ignore_ascii_case(&self.server_user) => {
                self.song_menu = None;
                self.link_menu = None;
                self.notify(i18n::tr("You can't block yourself."));
            }
            Message::BlockUser(name, on) => {
                self.song_menu = None;
                self.link_menu = None;
                self.set_blocked(name, on, false);
            }
            Message::SocialDone(result) => {
                self.activity_social_ms = 0;
                if let Err(e) = result {
                    self.activity_note = i18n::trf("The activity service could not be used: {}", &[e]);
                }
            }
            Message::SharingTold(ticket, result) => {
                if !self.share_telling.answered(ticket, result.is_ok(), now_ms()) {
                    return;
                }
                match result {
                    // What was refused while the service still held "off" is sent again: the profile and what plays.
                    Ok(()) if ticket.on => {
                        self.profile_sent_ms = 0;
                        self.activity_pushed = None;
                        self.activity_social_ms = 0;
                    }
                    Ok(()) => {}
                    Err(e) => {
                        self.activity_note_ok = false;
                        self.activity_note = i18n::trf("The activity service could not be used: {}", &[e]);
                        // An on is not tried again, so it is said; an off is, quietly.
                        if ticket.on {
                            self.notify(self.activity_note.clone());
                        }
                    }
                }
            }
            Message::SocialLoaded(result) => {
                self.activity_social_busy = false;
                match result {
                    Ok((follows, blocks, reactions)) => {
                        (self.social_heard, self.social_failed) = (true, false);
                        self.request_avatars(follows.followers.iter().chain(&follows.following).cloned().collect());
                        self.activity_followers = follows.followers;
                        self.activity_following = follows.following.into_iter().collect();
                        self.activity_blocked = blocks;
                        let newest = reactions.iter().map(|r| r.created_at_ms).max().unwrap_or(0);
                        if let Some(seen) = self.reactions_seen_ms {
                            // The newest one that arrived since the last look is told as a notice.
                            if let Some(r) = reactions.iter().filter(|r| r.created_at_ms > seen).max_by_key(|r| r.created_at_ms) {
                                let title = self.library.as_ref().and_then(|l| l.song(&r.song_id)).map_or_else(|| i18n::tr("your song").to_string(), |s| s.title.clone());
                                let words = i18n::trf("{} reacted with {} to “{}”.", &[r.from.clone(), received_emoji(&r.kind), title]);
                                self.notify_auto(words);
                            }
                        }
                        self.reactions_seen_ms = Some(newest.max(self.reactions_seen_ms.unwrap_or(0)));
                    }
                    Err(e) => {
                        let why = i18n::trf("The activity service could not be used: {}", &[e]);
                        self.social_failed = true;
                        self.activity_note = why;
                    }
                }
            }
            Message::OpenReact(user, song_id) => self.react_menu = Some((user, song_id)),
            Message::CloseReact => self.react_menu = None,
            Message::React(kind) => {
                if let (Some((to, song_id)), Some(service), Some(client)) = (self.react_menu.take(), self.activity_client.clone(), self.server.clone()) {
                    let auth = client.auth_for_service();
                    self.spawn(async move { Message::SocialDone(service_call(service, auth, move |c| { let (to, song_id) = (to.clone(), song_id.clone()); Box::pin(async move { c.react(&to, &song_id, kind).await }) }).await) });
                }
            }
            Message::ActivityRowMenu(user, song) => {
                self.link_menu = None;
                self.menu_user = Some(user);
                self.song_menu = Some((SongRef::Plain(song), self.cursor));
            }
            Message::OpenSuggest(item) => {
                self.song_menu = None;
                self.link_menu = None;
                self.suggest_at = self.cursor;
                self.suggest_pick = Some(item);
            }
            Message::CloseSuggest => self.suggest_pick = None,
            Message::SuggestTo(name) => {
                if let Some(item) = self.suggest_pick.take() {
                    self.suggest_item(&item, &name);
                }
            }
            Message::ChatSent(result, done) => match result {
                Ok(()) => {
                    if let Some(words) = done {
                        self.notify(words);
                    }
                }
                // The service said no: say why.
                Err(e) => self.notify(i18n::trf("It was not sent: {}", &[e])),
            },
            Message::OpenEmojiPick(target, at) => {
                self.react_menu = None;
                self.link_menu = None;
                self.emoji_at = at;
                self.emoji_pick = Some(target);
                self.emoji_search.clear();
                self.emoji_group = 0;
                self.tasks.push(iced::widget::operation::focus(iced::widget::Id::new("emoji-search")));
            }
            Message::CloseEmojiPick => self.emoji_pick = None,
            Message::ToggleNotes => {
                self.notes_open = !self.notes_open;
                self.notes_unread = false;
                self.link_menu = None;
            }
            Message::CloseNotes => self.notes_open = false,
            Message::ClearNotes => {
                let all = std::mem::take(&mut self.notes);
                self.notes_cleared.extend(all.iter().cloned());
                self.notes_unread = false;
                // The list's backdrop would take the first click on the notice's UNDO.
                self.notes_open = false;
                self.notify_undo(i18n::tr("Notifications cleared."), UndoAction::ClearedNotes(all));
            }
            Message::EmojiSearch(v) => self.emoji_search = v,
            Message::EmojiGroup(g) => {
                self.emoji_group = g;
                self.emoji_search.clear();
            }
            Message::EmojiPicked(emoji) => {
                match self.emoji_pick.take() {
                    Some(EmojiTarget::Song(user, song_id)) => {
                        self.notify(i18n::trf("Sent {} to {}.", &[emoji.clone(), user.clone()]));
                        self.party_call(move |c| { let (u, s, e) = (user.clone(), song_id.clone(), emoji.clone()); Box::pin(async move { c.react_emoji(&u, &s, &e).await }) });
                    }
                    None => {}
                }
            }
            Message::ChatLoaded(result) => {
                self.chat_busy = false;
                match result {
                    Ok(list) => {
                        let names: Vec<String> = list.iter().map(|m| m.from.clone()).collect();
                        let me = self.server_user.clone();
                        let newest_other = list.iter().filter(|m| !m.from.eq_ignore_ascii_case(&me)).map(|m| m.id).max().unwrap_or(0);
                        self.chat = list;
                        self.request_avatars(names);
                        // Suggested songs the library copy does not know are asked of the server, so their cards can play them.
                        let unknown: Vec<String> = self
                            .chat
                            .iter()
                            .filter_map(|m| m.song_id.clone())
                            .filter(|id| !id.contains(':') && !self.library.as_ref().is_some_and(|l| l.song(id).is_some()))
                            .collect();
                        for id in unknown {
                            self.ask_suggested_song(id);
                        }
                        // As DJ: whispers from the party are suggestions and songs for the queue.
                        self.party_collect();
                        if !self.chat_loaded_once {
                            // What was there before the program looked is not news.
                            self.chat_loaded_once = true;
                            self.chat_notified_id = newest_other;
                        } else if newest_other > self.chat_notified_id {
                            // A song someone suggested to you: a notice with PLAY and ADD TO QUEUE (it also stays in the Party widget).
                            let me_l = me.to_lowercase();
                            // (A party's "add to the queue" and "taken back" are the DJ's to handle, without a notice of their own.)
                            let suggestion = self.chat.iter().filter(|m| m.id > self.chat_notified_id && m.to.is_some() && m.from.to_lowercase() != me_l).filter_map(|m| m.song_id.as_ref().map(|id| (m.from.clone(), id.clone()))).rfind(|(_, id)| !id.starts_with("add:") && !id.starts_with("drop:"));
                            self.chat_notified_id = newest_other;
                            if let Some((from, song_id)) = suggestion {
                                let body = self.chat.iter().find(|m| m.song_id.as_deref() == Some(song_id.as_str())).map(|m| m.body.clone()).unwrap_or_default();
                                let (title, song, open) = self.suggestion_of(&song_id, &body);
                                // A song the library copy does not have (yet): it still plays by its id, and SYNC LIBRARY
                                // brings it into the lists.
                                let missing = open.is_none() && !self.library.as_ref().is_some_and(|l| l.song(&song_id).is_some());
                                if missing {
                                    self.ask_suggested_song(song_id.clone());
                                }
                                let words = if missing && self.suggested_songs.get(&song_id).is_some_and(Option::is_none) {
                                    i18n::trf("{} suggests “{}”, but it isn't on your server.", &[from, title.clone()])
                                } else {
                                    i18n::trf("{} suggests “{}”.", &[from, title.clone()])
                                };
                                self.notify_auto(words);
                                if self.notice.as_ref().is_some_and(|(w, _)| w.contains(&title)) {
                                    self.notice_song = song;
                                    self.notice_open = open;
                                    if missing && !self.suggested_songs.get(&song_id).is_some_and(Option::is_none) {
                                        self.notice_sync = Some(SyncAsk { song_id: song_id.clone(), title: title.clone(), running: false, done: false });
                                    }
                                }
                            }
                        }
                    }
                    Err(e) => {
                        let why = i18n::trf("The activity service could not be used: {}", &[e]);
                        self.activity_note = why;
                    }
                }
            }
            Message::PartyLoaded(result) => {
                self.party_busy = false;
                match result {
                    Ok(state) => {
                        self.party_heard_ms = now_ms();
                        if let (Some(before), Some(now)) = (&self.party, &state.party) {
                            if before.leader != now.leader {
                                let dj = self.is_me(&now.leader);
                                let words = if dj { i18n::tr("You are the DJ now.").to_string() } else { i18n::trf("{} is the DJ now.", &[now.leader.clone()]) };
                                self.notify_auto(words);
                            } else if now.members.len() < before.members.len() {
                                if let Some(gone) = before.members.iter().find(|m| !now.members.contains(m)) {
                                    self.notify_auto(i18n::trf("{} left the party.", &[gone.clone()]));
                                }
                            } else if now.members.len() > before.members.len() {
                                if let Some(new) = now.members.iter().find(|m| !before.members.contains(m)) {
                                    self.notify_auto(i18n::trf("{} joined the party.", &[new.clone()]));
                                }
                            }
                        } else if self.party.is_some() && state.party.is_none() {
                            self.notify_auto(i18n::tr("The party has ended."));
                        }
                        if let Some(new) = state.invites.iter().find(|i| !self.party_invites.iter().any(|o| o.party_id == i.party_id)) {
                            if self.party_seen {
                                let words = i18n::trf("{} invited you to a party.", &[new.from.clone()]);
                                let widget_open = self.layout.has(Item::Chat) || self.dock_shows(Item::Chat);
                                // With the Party widget closed the notice itself answers it, and stays longer; a notice that
                                // still offers Undo is not pushed away (the invitation waits in the widget and the bell).
                                if widget_open || self.notice_undo.is_some() || self.notice_held() {
                                    self.notify_auto(words);
                                } else {
                                    self.notify(words);
                                    self.notice_invite = Some(new.party_id);
                                }
                            }
                        }
                        let mut names: Vec<String> = state.party.iter().flat_map(|p| p.members.clone()).collect();
                        names.extend(state.invites.iter().map(|i| i.from.clone()));
                        self.request_avatars(names);
                        if let Some(p) = &state.party {
                            self.party_invited.retain(|n, _| !p.members.contains(n));
                        }
                        self.party_seen = true;
                        self.party = state.party;
                        self.party_invites = state.invites;
                        // An invitation that ran out, was taken or was declined elsewhere leaves the notice too.
                        if self.notice_invite.is_some_and(|id| !self.party_invites.iter().any(|i| i.party_id == id)) {
                            self.notice_invite = None;
                            self.notice = None;
                        }
                        // The question about leaving goes with its invitation (run out, or the party filled).
                        if matches!(&self.choice, Some(Choice::SwitchParty { id, .. }) if !self.party_invites.iter().any(|i| i.party_id == *id)) {
                            self.choice = None;
                        }
                        if self.party.is_none() {
                            self.party_key = None;
                            self.party_leader_entry = None;
                        } else {
                            // Look at the DJ's playback at once instead of waiting for the next round.
                            self.activity_ms = 0;
                        }
                        self.party_sync();
                    }
                    Err(e) => self.activity_note = i18n::trf("The activity service could not be used: {}", &[e]),
                }
            }
            Message::PartyDone(result) => {
                self.party_ms = 0;
                if let Err(e) = result {
                    self.notify(e);
                }
            }
            Message::TogglePartyPick => {
                self.link_menu = None;
                self.party_pick = !self.party_pick;
            }
            Message::ClosePartyPick => self.party_pick = false,
            Message::PartyInviteUser(name) => {
                self.party_pick = false;
                self.link_menu = None;
                self.song_menu = None;
                if self.party.as_ref().is_some_and(|p| p.members.len() + self.party_invited.keys().filter(|n| self.invite_waits(n)).count() >= vizamba_core::activity::PARTY_MAX) {
                    self.notify(i18n::tr("The party is full."));
                    return;
                }
                self.party_invited.insert(name.clone(), now_ms());
                self.notify(i18n::trf("Invited {} to the party.", &[name.clone()]));
                self.party_call(move |c| { let n = name.clone(); Box::pin(async move { c.party_invite(&n).await }) });
            }
            Message::PartyAccept(id) => {
                if self.notice_invite == Some(id) {
                    self.notice_invite = None;
                    self.notice = None;
                }
                // Already in a party with others: the service would refuse, and leaving is the user's call.
                if self.party.as_ref().is_some_and(|p| p.members.len() > 1) {
                    let from = self.party_invites.iter().find(|i| i.party_id == id).map(|i| i.from.clone()).unwrap_or_default();
                    self.choice = Some(Choice::SwitchParty { id, from });
                    return;
                }
                self.party_invites.retain(|i| i.party_id != id);
                self.party_call(move |c| Box::pin(async move { c.party_accept(id).await }));
            }
            Message::PartyDecline(id) => {
                self.party_invites.retain(|i| i.party_id != id);
                self.party_call(move |c| Box::pin(async move { c.party_decline(id).await }));
            }
            Message::PartyLeave => {
                self.link_menu = None;
                // The DJ of a party with others is asked first, and told who carries on (the longest-standing member).
                if let Some(next) = self.party.as_ref().filter(|p| self.is_me(&p.leader) && p.members.len() > 1).and_then(|p| p.members.iter().find(|m| !self.is_me(m)).cloned()) {
                    self.choice = Some(Choice::LeaveAsDj { next });
                    return;
                }
                self.update_inner(Message::PartyLeaveNow);
            }
            Message::PartyLeaveNow => {
                self.link_menu = None;
                self.party = None;
                self.party_key = None;
                self.party_leader_entry = None;
                self.party_call(|c| Box::pin(async move { c.party_leave().await }));
            }
            Message::PartyMakeDj(name) => {
                self.link_menu = None;
                self.party_call(move |c| { let n = name.clone(); Box::pin(async move { c.party_make_dj(&n).await }) });
            }
            Message::PartyRemove(name) => {
                self.link_menu = None;
                self.party_call(move |c| { let n = name.clone(); Box::pin(async move { c.party_remove(&n).await }) });
            }
            Message::PartyMemberMenu(name) => {
                let Some(party) = self.party.clone() else { return };
                let mut items = Vec::new();
                if self.is_me(&name) {
                    items.push(MenuItem::new(Group::Destructive, ph::SIGN_OUT, i18n::tr("Leave the party"), Message::PartyLeave));
                } else {
                    items.push(MenuItem::new(Group::GoTo, ph::USER, i18n::trf("Open {}'s profile", &[name.clone()]), Message::ShowUser(name.clone())));
                    if self.is_me(&party.leader) {
                        items.push(MenuItem::new(Group::Library, ph::CROWN, i18n::trf("Make {} the DJ", &[name.clone()]), Message::PartyMakeDj(name.clone())));
                        items.push(MenuItem::new(Group::Destructive, ph::X, i18n::trf("Remove {} from the party", &[name.clone()]), Message::PartyRemove(name.clone())));
                    }
                }
                self.song_menu = None;
                self.link_menu = Some((items, self.cursor));
            }
            _ => debug_assert!(false, "routed to the wrong place"),
        }
    }

    pub(super) fn on_people(&mut self, msg: Message) {
        match msg {
            Message::ApplyActivityService => {
                let typed = self.activity_input.trim().to_string();
                self.activity_note_ok = false;
                if typed.is_empty() {
                    self.activity_service.clear();
                    self.rebuild_activity_client();
                    self.activity_note = i18n::tr("The activity service is switched off. Only your server is used.").to_string();
                    self.activity_note_ok = true;
                    self.notify(self.activity_note.clone());
                } else if let Some((address, upgraded)) = normalize_service_address(&typed) {
                    self.activity_service = address.clone();
                    self.activity_input = address;
                    self.activity_ms = 0;
                    self.rebuild_activity_client();
                    if let (Some(service), Some(client)) = (self.activity_client.clone(), self.server.clone()) {
                        self.activity_note = if upgraded { i18n::tr("Using https. Checking the activity service…").to_string() } else { i18n::tr("Checking the activity service…").to_string() };
                        let auth = client.auth_for_service();
                        self.spawn(async move { Message::ActivityServiceTested(service_presence(service, auth).await.map(|list| list.len())) });
                    } else if self.server.is_none() {
                        self.activity_note = i18n::tr("Connect to a server first").to_string();
                    }
                } else {
                    self.activity_note = i18n::tr("That address is not valid.").to_string();
                    self.notify(self.activity_note.clone());
                }
            }
            Message::ActivityServiceTested(result) => match result {
                Ok(n) => {
                    self.activity_note_ok = true;
                    self.activity_note = if n == 0 { i18n::tr("Connected to the activity service. Nobody else is listening right now.").to_string() } else { i18n::trf("Connected to the activity service. {} listening right now.", &[n.to_string()]) };
                    self.notify(self.activity_note.clone());
                    self.activity_social_ms = 0;
                    self.profile_sent_ms = 0;
                }
                Err(e) => {
                    self.activity_note_ok = false;
                    self.activity_note = i18n::trf("The activity service could not be used: {}", &[e]);
                    self.notify(self.activity_note.clone());
                }
            },
            Message::ProfileTab(tab) => self.profile_tab = tab,
            Message::ShowUser(name) => {
                if name.eq_ignore_ascii_case(&self.server_user) || self.server.is_none() {
                    self.update_inner(Message::Navigate(Nav::Profile));
                } else {
                    self.remember_page();
                    let held = self.history_restoring;
                    self.history_restoring = true; // the step is noted already
                    self.update_inner(Message::Navigate(Nav::Profile));
                    self.history_restoring = held;
                    self.viewed_user = Some(name.clone());
                    self.viewed_profile = None;
                    self.avatars_asked.remove(&name);
                    self.viewed_ms = 0;
                    self.load_viewed_user();
                }
            }
            Message::OpenPeople(kind) => {
                if self.people_page != Some(kind) {
                    self.remember_page();
                    self.people_page = Some(kind);
                }
            }
            Message::UserProfileLoaded(name, result) => {
                if self.viewed_user.as_deref() == Some(name.as_str()) {
                    if let Ok(p) = &result {
                        self.request_avatars(p.follower_names.iter().chain(&p.following_names).flatten().cloned().collect());
                    }
                    self.viewed_profile = Some((name, result));
                    // Their top artists' pictures are wanted now.
                    self.request_covers();
                }
            }
            Message::AvatarStandIn(name, bytes) => {
                if !self.user_avatars.contains_key(&name) {
                    if let Some(face) = bytes.and_then(Face::read) {
                        self.user_avatars.insert(name.clone(), face);
                    }
                }
                // Asked again soon, not only after the usual ten minutes.
                self.avatars_asked.insert(name, now_ms().saturating_sub(AVATAR_RETRY_MS - AVATAR_SOON_MS));
            }
            Message::UserAvatarLoaded(name, bytes, from_service) => {
                let own = name.eq_ignore_ascii_case(&self.server_user);
                match bytes.and_then(Face::read) {
                    Some(face) => {
                        self.user_avatars.insert(name, face);
                        if own && from_service {
                            self.own_avatar_custom = true;
                        }
                    }
                    None => {
                        self.user_avatars.remove(&name);
                        if own && from_service {
                            self.own_avatar_custom = false;
                        }
                    }
                }
            }
            Message::ChooseProfilePicture => {
                if self.activity_client.is_none() {
                    self.notify(if self.can(Feature::ActivityService) { i18n::tr("Set the address of the activity service in Settings > Online to change your picture.") } else { i18n::tr("The Activity service works with Navidrome and other Subsonic servers only.") });
                } else {
                    self.tasks.push(Task::perform(
                        async { rfd::AsyncFileDialog::new().set_title(i18n::tr("Choose your picture")).add_filter(i18n::tr("Pictures"), &["png", "jpg", "jpeg", "gif", "webp"]).pick_file().await.map(|f| f.path().to_path_buf()) },
                        Message::ProfilePicturePicked,
                    ));
                }
            }
            Message::ProfilePicturePicked(path) => {
                if let Some(path) = path {
                    self.open_picture_editor(path);
                }
            }
            Message::PictureEdit(m) => self.picture_edit_update(m),
            Message::RemoveProfilePicture => {
                if let (Some(service), Some(client)) = (self.activity_client.clone(), self.server.clone()) {
                    let auth = client.auth_for_service();
                    self.own_avatar_custom = false;
                    self.user_avatars.remove(&self.server_user);
                    self.avatars_asked.remove(&self.server_user);
                    self.spawn(async move { Message::SocialDone(service_call(service, auth, |c| Box::pin(async move { c.delete_avatar().await })).await) });
                    self.notify(i18n::tr("Your picture was removed from the activity service."));
                }
            }
            Message::ToggleChat => {
                let open = self.layout.has(Item::Chat);
                if !open && !self.page_keeps_room_for(Item::Chat) {
                    self.notify(i18n::tr("There is no room for the party widget. Make the window wider, or narrow another widget first."));
                    return;
                }
                self.change_layout(Item::Chat, |l| if open { l.remove(Item::Chat) } else { l.add(Item::Chat) });
                if self.layout.has(Item::Chat) {
                    // Opening it: the newest suggestions are asked for at once.
                    self.chat_ms = 0;
                } else if !open {
                    self.notify(i18n::tr("There is no room for the party widget. Make the window wider, or narrow another widget first."));
                }
            }
            _ => debug_assert!(false, "routed to the wrong place"),
        }
    }

    pub(super) fn on_dock(&mut self, msg: Message) {
        match msg {
            Message::DockToggle => {
                self.dock_options = false;
                if self.dock_available() {
                    self.dock_open = !self.dock_open;
                    self.dock_open_ms = now_ms();
                    if self.dock_open {
                        // Opening, the shortcut glides to the corner it is nearest (it rests only in the four corners).
                        self.dock_goal = Some(self.dock_corner());
                    }
                }
            }
            Message::DockPress => {
                if let Some(geo) = self.dock_geo() {
                    self.dock_press = Some(DockPress { start: self.cursor, grab: iced::Vector::new(self.cursor.x - geo.button.x, self.cursor.y - geo.button.y), dragging: false });
                }
            }
            Message::DockOptions => self.dock_options = !self.dock_options,
            Message::DockPick(item) => {
                if Self::dock_items().contains(&item) && !self.layout.has(item) {
                    self.dock_item = item;
                    self.dock_options = false;
                    self.dock_open_ms = now_ms();
                }
            }
            Message::DockSize(i) => self.dock_size = i.min(size::DOCK_SIZES.len() - 1),
            Message::DockBg(i) => self.dock_bg = if i == 0 { 0 } else { 2 },
            Message::DockAutoHide => self.dock_auto_hide = !self.dock_auto_hide,
            Message::DockCloseOnClick => self.dock_close_outside = !self.dock_close_outside,
            Message::DockProbed => {}
            Message::DockHide => {
                self.dock_visible = false;
                self.dock_open = false;
                self.dock_options = false;
                self.notify(i18n::tr("The shortcut is hidden. Switch it on again in Settings > Appearance."));
            }
            Message::ToggleDock => {
                self.dock_visible = !self.dock_visible;
                self.dock_open = false;
                self.dock_options = false;
            }
            Message::KRunner(command) => self.run_krunner(command),
            Message::AvatarLoaded(url, bytes) => {
                if url == self.server_url {
                    self.avatar = bytes.and_then(Face::read);
                }
            }
            _ => debug_assert!(false, "routed to the wrong place"),
        }
    }
}
