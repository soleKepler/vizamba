//! Overlays, history, KRunner, media keys and headset presses.

use super::*;

impl App {
    /// Index of the playing entry in the queue list (for display).
    pub(super) fn current_index(&self) -> usize {
        self.queue.current_index().unwrap_or(0)
    }

    /// iced's entry point: handle the message, then hand over any window commands it queued.
    pub(super) fn overlay_key(&self) -> Option<u64> {
        use std::hash::{Hash, Hasher};
        let point = |p: Point| (p.x as i32, p.y as i32);
        // A link's menu over a dialog (a text field's) is left out: it must not bring the dialog in again.
        let link = self.link_menu.as_ref().filter(|_| self.dialog.is_none()).map(|(_, at)| point(*at));
        if self.dialog.is_none() && link.is_none() && self.popup.is_none() && self.home_menu.is_none() && self.song_menu.is_none() && self.panel_menu.is_none() && self.lyric_menu.is_none() && self.bar_more.is_none() && self.react_menu.is_none() && !self.party_pick && self.emoji_pick.is_none() && self.suggest_pick.is_none() && !self.notes_open && self.devices.menu.is_none() {
            return None;
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.dialog.as_ref().map(std::mem::discriminant).hash(&mut h);
        self.popup.map(|p| p as u8).hash(&mut h);
        self.home_menu.map(|s| (s.name(), point(self.home_menu_at))).hash(&mut h);
        self.song_menu.as_ref().map(|(_, at)| point(*at)).hash(&mut h);
        self.panel_menu.map(|(item, at)| (item as u8, point(at))).hash(&mut h);
        link.hash(&mut h);
        self.lyric_menu.hash(&mut h);
        self.party_pick.hash(&mut h);
        self.devices.menu.is_some().hash(&mut h);
        self.emoji_pick.is_some().hash(&mut h);
        self.suggest_pick.is_some().hash(&mut h);
        self.notes_open.hash(&mut h);
        self.bar_more.map(point).hash(&mut h);
        self.react_menu.as_ref().map(|(u, _)| u.clone()).hash(&mut h);
        Some(h.finish())
    }

    /// What is open of what fades out when it closes.
    pub(super) fn shown(&self) -> Shown {
        use std::hash::{Hash, Hasher};
        let hash = |of: &dyn Fn(&mut std::collections::hash_map::DefaultHasher)| {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            of(&mut h);
            h.finish()
        };
        let point = |p: Point| (p.x as i32, p.y as i32);
        let home = self.home_menu.map(|s| (s.name(), point(self.home_menu_at)));
        let song = self.song_menu.as_ref().map(|(_, at)| point(*at));
        let panel = self.panel_menu.map(|(item, at)| (item as u8, point(at)));
        let link = self.link_menu.as_ref().map(|(_, at)| point(*at));
        Shown {
            dialog: self.dialog.as_ref().map(|d| hash(&|h| std::mem::discriminant(d).hash(h))),
            menu: (home.is_some() || song.is_some() || panel.is_some() || link.is_some()).then(|| hash(&|h| (home, song, panel, link).hash(h))),
        }
    }

    /// The view has drawn this dialog or menu: the one that leaves if the next message closes it.
    pub(super) fn drew(&self, ghost: Ghost) {
        *self.last_overlay.borrow_mut() = Some(ghost);
        self.last_overlay_shown.set(self.shown());
    }

    /// After a message: a dialog or menu it closed is kept a moment, to fade out.
    pub(super) fn keep_closed(&mut self, before: Shown) {
        let after = self.shown();
        if after == before {
            return;
        }
        let drawn = self.last_overlay_shown.get();
        let Some(ghost) = self.last_overlay.get_mut().take() else { return };
        let (was, is, drawn) = match ghost {
            Ghost::Menu { .. } => (before.menu, after.menu, drawn.menu),
            Ghost::Dialog(_) => (before.dialog, after.dialog, drawn.dialog),
        };
        // (Two messages with no frame between them: what was drawn may be older than what has just closed.)
        if drawn != was || !motion::hands_over(was, is, self.animations) {
            return;
        }
        // These cannot be drawn once closed. The password in a sign-in code and the wait for a phone end with their
        // dialog, and a disconnect takes away the server the question names.
        match ghost {
            Ghost::Dialog(Dialog::PhoneQr | Dialog::PhoneLogin) => return,
            Ghost::Dialog(Dialog::ConfirmDisconnect) if self.server.is_none() => return,
            _ => {}
        }
        self.leaving_under = after.dialog.is_some() && after.dialog != before.dialog;
        self.leaving = Some((ghost, Instant::now()));
    }

    /// Drop what has finished leaving. Any message does it, so the tick does when no frame is drawn (a hidden window).
    pub(super) fn drop_left(&mut self) {
        let done = |since: Instant| motion::gone(since) >= 1.0;
        if self.leaving.as_ref().is_some_and(|(_, since)| done(*since)) {
            self.leaving = None;
        }
        if self.leaving_notice.as_ref().is_some_and(|(_, since)| done(*since)) {
            self.leaving_notice = None;
        }
        if self.leaving_update.is_some_and(done) {
            self.leaving_update = None;
        }
        if self.row_gap.is_some_and(|(.., since)| since.elapsed() >= motion::PAGE) {
            self.row_gap = None;
        }
        if self.changelog_shut.is_some_and(|(_, since)| since.elapsed() >= motion::PAGE) {
            self.changelog_shut = None;
        }
        if self.pins_shut.is_some_and(|since| since.elapsed() >= motion::PAGE) {
            self.pins_shut = None;
        }
    }

    /// The lists as they are before `msg`, when it could open a gap in one of them.
    pub(super) fn listed_before(&mut self, msg: &Message) -> Option<Listed> {
        if !self.animations || !may_change_a_list(msg) {
            return None;
        }
        // Nothing to watch, so no gap either. (The first song into an empty queue arrives at once.)
        if self.queue.len() == 0 && self.playlist_page.is_none() {
            self.row_gap = None;
            return None;
        }
        Some(self.listed())
    }

    pub(super) fn listed(&self) -> Listed {
        let page = self.playlist_page.as_ref().map(|p| {
            let list = if p.playlist.id == FAVOURITES_ID { ListId::Favourites } else { ListId::Playlist };
            (list, motion::key(&p.playlist.id), p.songs.iter().map(|s| motion::key(&s.id)).collect())
        });
        Listed { queue: self.queue.order(), scroll: self.qscroll, page }
    }

    /// After a message: one row gone from a list or come to it opens a gap there; any other change to that list is instant.
    pub(super) fn note_gap(&mut self, before: Listed) {
        // A drag, and the slide after one, place the queue's rows themselves.
        if self.qdrag.is_some() || self.fq_drag.is_some() || self.qanim.is_some() {
            self.row_gap = None;
            return;
        }
        let after = self.listed();
        let now = Instant::now();
        if after.queue != before.queue {
            self.row_gap = motion::one_changed(&before.queue, &after.queue).map(|(at, inserting)| (ListId::Queue, at, inserting, now));
            // Only the row or so that the shorter list gives back; a jump to another part of the list stays a jump.
            let jump = self.qscroll - before.scroll;
            self.row_gap_jump = if jump.abs() <= QUEUE_ROW_H { jump } else { 0.0 };
            return;
        }
        let page = |l: &Listed| l.page.as_ref().map(|p| p.1);
        if page(&before) != page(&after) {
            // Another page, or none: a gap in the page that was there goes with it.
            if self.row_gap.is_some_and(|(list, ..)| list != ListId::Queue) {
                self.row_gap = None;
            }
        } else if let (Some((_, _, old)), Some((list, _, new))) = (&before.page, &after.page) {
            if old != new {
                self.row_gap = motion::one_changed(old, new).map(|(at, inserting)| (*list, at, inserting, now));
            }
        }
    }

    /// The gap in `list` now: its place, whether a row is coming, and how far along the movement is.
    pub(super) fn gap_in(&self, list: ListId) -> Option<(usize, bool, f32)> {
        let (of, at, inserting, since) = self.row_gap?;
        let dragged = of == ListId::Queue && (self.qdrag.is_some() || self.fq_drag.is_some());
        (of == list && self.animations && !dragged).then(|| (at, inserting, motion::ease(motion::Curve::Out, since.elapsed().as_secs_f32() / motion::PAGE.as_secs_f32())))
    }

    pub(super) fn opens_page(msg: &Message) -> bool {
        matches!(
            msg,
            Message::ShowArtist(..)
                | Message::ShowGenre(..)
                | Message::OpenAlbumPage(..)
                | Message::OpenPlaylistPage(..)
                | Message::OpenFavouritesPage
                | Message::OpenPin(..)
                | Message::OpenPeople(..)
                | Message::Navigate(..)
        )
    }

    pub(super) fn update(&mut self, msg: Message) -> Task<Message> {
        // The password in a sign-in code never outlives its dialog.
        if self.phone_qr.is_some() && !matches!(self.dialog, Some(Dialog::PhoneQr)) {
            self.phone_qr = None;
        }
        // The picture editor ends with its dialog.
        if self.pic_edit.is_some() && !matches!(self.dialog, Some(Dialog::PictureEditor)) {
            self.pic_edit = None;
        }
        // The wait for the phone ends with its dialog.
        if self.phone_login.is_some() && !matches!(self.dialog, Some(Dialog::PhoneLogin)) {
            self.phone_login = None;
        }
        let history = matches!(msg, Message::Undo | Message::Redo);
        // Opening a page (a link, a tile, the navigation) shows it from its top: the page's scroll
        // area is one widget, so without this it would keep the place of the page before.
        // (A choice in a right-click menu arrives wrapped in `MenuChoose`.)
        let opens_page = match &msg {
            Message::MenuChoose(inner) => Self::opens_page(inner),
            other => Self::opens_page(other),
        };
        self.drop_left();
        let before = self.overlay_key();
        let shown = self.shown();
        let notice = self.notice.as_ref().map(|(words, at)| (words.clone(), self.notice_look(*at)));
        let boxed = self.update_box_shown();
        let listed = self.listed_before(&msg);
        let held = self.update_held(msg);
        self.fit_party_strip();
        if let Some(listed) = listed {
            self.note_gap(listed);
        }
        self.dock_pick_free();
        if opens_page && !held {
            self.page_scroll = 0.0;
            self.pending_scroll = None;
            self.tasks.push(iced::widget::operation::scroll_to(page_scroll_id(), scrollable::AbsoluteOffset { x: 0.0, y: 0.0 }));
        }
        let after = self.overlay_key();
        if after != before {
            self.popup_t = if after.is_some() && self.animations { 0.0 } else { 1.0 };
        }
        self.keep_closed(shown);
        // A notice that is gone leaves; one that is replaced just gives way to the new one.
        if self.notice.is_some() {
            self.leaving_notice = None;
        } else if let Some((words, look)) = notice.filter(|_| self.animations) {
            self.leaving_notice = Some((words, Instant::now()));
            self.leaving_notice_look = look;
        }
        if self.update_box_shown() {
            self.leaving_update = None;
        } else if boxed && self.animations {
            self.leaving_update = Some(Instant::now());
        }
        if !history {
            self.track_layout_history();
        }
        self.share_library_with_krunner();
        self.support_show_if_free();
        self.anim_cover_sync();
        Task::batch(self.tasks.drain(..))
    }

    /// Edit Mode history: remember the layout from before a change, once the change is done.
    pub(super) fn track_layout_history(&mut self) {
        // A resize or a bar span is one change, however many steps it takes.
        if !self.edit || self.resizing.is_some() || self.bar_span.is_some() || self.split_drag.is_some() || self.layout.same_arrangement(&self.layout_checkpoint) {
            return;
        }
        self.layout_undo.push(std::mem::replace(&mut self.layout_checkpoint, self.layout.clone()));
        if self.layout_undo.len() > 100 {
            self.layout_undo.remove(0);
        }
        self.layout_redo.clear();
    }

    /// Hand KRunner's thread the library it searches, when the library has changed.
    pub(super) fn share_library_with_krunner(&mut self) {
        let now = self.library.as_ref().map_or(0, |l| Arc::as_ptr(l) as usize);
        if now == self.krunner_library {
            return;
        }
        self.krunner_library = now;
        if let Ok(mut shared) = self.krunner_shared.lock() {
            shared.library = self.library.clone();
        }
    }

    /// What KRunner asked for: the same actions the player's own buttons and menus do.
    pub(super) fn run_krunner(&mut self, command: krunner::Command) {
        use krunner::Command as C;
        let playing = !(self.paused || self.finished) && self.player.is_some();
        match command {
            C::Play => {
                if self.waiting.is_some() {
                    self.skip_wait();
                } else if self.player.is_some() && !playing {
                    self.update_inner(Message::TogglePause);
                } else if self.player.is_none() {
                    self.notify(i18n::tr("Nothing is playing. Type a song, album or artist to play one."));
                }
            }
            C::Pause => {
                if self.waiting.is_some() {
                    self.hold_wait();
                } else if playing {
                    self.update_inner(Message::TogglePause);
                }
            }
            C::Next => self.update_inner(Message::Next),
            C::Previous => self.update_inner(Message::Previous),
            C::ToggleShuffle => self.update_inner(Message::ToggleShuffle),
            C::Volume(v) => self.update_inner(Message::Volume(v)),
            C::PlaySong(id) => {
                if let Some(song) = self.library.as_ref().and_then(|l| l.song(&id)).cloned() {
                    self.update_inner(Message::PlaySong(Box::new(song)));
                }
            }
            C::QueueSong(id) => {
                if let Some(song) = self.library.as_ref().and_then(|l| l.song(&id)).cloned() {
                    self.update_inner(Message::AddToQueue(Box::new(song)));
                }
            }
            C::PlayAlbum(id) => self.update_inner(Message::OpenAlbum(id)),
            C::OpenAlbum(id) => {
                self.reveal_main();
                self.update_inner(Message::OpenAlbumPage(id));
            }
            C::Search(text) => {
                self.reveal_main();
                self.update_inner(Message::Navigate(Nav::Home));
                self.update_inner(Message::SearchInput(text));
            }
            C::OpenArtist(id) => {
                let name = self.library.as_ref().and_then(|l| l.artists.iter().find(|a| a.id == id)).map(|a| a.name.clone()).unwrap_or_default();
                self.reveal_main();
                self.update_inner(Message::ShowArtist(id, name));
            }
        }
    }

    pub(super) fn reveal_main(&mut self) {
        self.lyrics_full = false;
        self.lyric_menu = None;
        self.song_menu = None;
        match self.window_id {
            Some(id) => self.tasks.push(iced::window::gain_focus(id)),
            None => self.toggle_window(),
        }
    }

    /// What the system's media controls ask.
    pub(super) fn media_event(&mut self, event: souvlaki::MediaControlEvent) {
        if self.prefs.ignore_remote_stop && event == souvlaki::MediaControlEvent::Stop {
            return;
        }
        let playing = !(self.paused || self.finished) && self.player.is_some();
        let command = match (self.waiting, &event) {
            // During the pause between songs: Pause holds the countdown, Play starts the next song.
            (Some(_), souvlaki::MediaControlEvent::Pause | souvlaki::MediaControlEvent::Stop) => {
                self.hold_wait();
                None
            }
            // The single play/pause key (and the system's button) is a Pause while the countdown runs, because the
            // system is told the music is playing then; once held it is a Play.
            (Some(_), souvlaki::MediaControlEvent::Toggle) if !self.paused => {
                self.hold_wait();
                None
            }
            (Some(_), souvlaki::MediaControlEvent::Play | souvlaki::MediaControlEvent::Toggle) => Some(media::Command::TogglePause),
            _ => media::command_for(&event, playing, SEEK_STEP),
        };
        match command {
            Some(media::Command::TogglePause) => self.update_inner(Message::TogglePause),
            Some(media::Command::Next) => self.update_inner(Message::Next),
            Some(media::Command::Previous) => self.update_inner(Message::Previous),
            Some(media::Command::SeekBy(_) | media::Command::SeekTo(_)) if self.follows_dj() => {
                self.tell_dj_drives();
                self.media_dirty = 3; // the system is told again where the player really is
            }
            // A station on the air cannot be sought.
            Some(media::Command::SeekBy(_) | media::Command::SeekTo(_)) if self.radio_live() => {
                self.media_dirty = 3;
            }
            Some(media::Command::SeekBy(secs)) if self.cast_active() => {
                self.cast_seek(self.position + secs);
                self.media_dirty = 3;
            }
            Some(media::Command::SeekTo(secs)) if self.cast_active() => {
                self.cast_seek(secs);
                self.media_dirty = 3;
            }
            Some(media::Command::SeekBy(secs)) => {
                if let Some(p) = &self.player {
                    p.seek_relative(secs);
                    self.seeked();
                }
                self.media_dirty = 3; // the engine seeks a moment later: publish the new position a few ticks in a row
            }
            Some(media::Command::SeekTo(secs)) => {
                if let Some(p) = &self.player {
                    p.seek(Duration::from_secs_f64(secs.max(0.0)));
                    self.seeked();
                }
                self.media_dirty = 3; // the engine seeks a moment later: publish the new position a few ticks in a row
            }
            Some(media::Command::SetVolume(v)) => self.update_inner(Message::Volume(v)),
            None => {}
        }
    }

    /// Acts on a run of presses that no further press has followed.
    pub(super) fn settle_presses(&mut self, now: std::time::Instant) {
        if let Some(count) = self.presses.due(now) {
            self.pressed(count);
        }
    }

    /// The action of `count` presses of the Play/Pause key. A party's lock applies as to the buttons on screen.
    pub(super) fn pressed(&mut self, count: u8) {
        match self.prefs.presses.get(usize::from(count).saturating_sub(1)).copied() {
            Some(presses::PLAY_PAUSE) => self.media_event(souvlaki::MediaControlEvent::Toggle),
            Some(presses::NEXT) => self.update_inner(Message::Next),
            Some(presses::PREVIOUS) => self.update_inner(Message::Previous),
            Some(presses::FAVOURITE) => self.update_inner(Message::ToggleFavourite),
            Some(presses::REPEAT) => self.update_inner(Message::CycleRepeat),
            Some(presses::SHUFFLE) => self.update_inner(Message::ToggleShuffle),
            _ => {}
        }
    }
}
