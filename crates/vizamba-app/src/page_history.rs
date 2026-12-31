//! Back, forward and where each page was left.

use super::*;

impl App {
    /// Width available to the page's content (inside its padding and scrollbar).
    /// The middle section's rectangle in the window.
    pub(super) fn middle_rect(&self) -> Option<Rectangle> {
        let g = if self.edit { EDIT_GAP } else { 0.0 };
        self.layout.geometry(self.window, g).columns.into_iter().find(|(i, _)| *i == Item::Middle).map(|(_, r)| r)
    }

    /// An album or playlist page is open on top of the current page.
    pub(super) fn sub_page_open(&self) -> bool {
        self.album_page.is_some() || self.playlist_page.is_some() || self.artist_page.is_some() || self.all_page.is_some() || ((self.viewed_user.is_some() || self.people_page.is_some()) && self.nav == Nav::Profile)
    }

    /// Where the user is now.
    pub(super) fn page_state(&self) -> PageState {
        PageState {
            person: self.viewed_user.clone().filter(|_| self.nav == Nav::Profile),
            people: self.people_page.filter(|_| self.nav == Nav::Profile),
            nav: self.nav,
            artist: self.artist_page.as_ref().map(|a| (a.id.clone(), a.name.clone())).or_else(|| self.artist_filter.clone()),
            genre: self.genre_filter.clone(),
            overlay: self
                .all_page
                .map(Overlay::All)
                .or_else(|| self.album_page.as_ref().map(|d| Overlay::Album(d.album.id.clone())))
                .or_else(|| self.playlist_page.as_ref().map(|p| Overlay::Playlist(p.playlist.id.clone()))),
            search: self.search.clone(),
            scroll: self.page_scroll,
            albums_shown: self.albums_shown,
            artists_shown: self.artists_shown,
            settings: (self.nav == Nav::Settings).then(|| self.settings_place()),
        }
    }

    pub(super) fn settings_place(&self) -> SettingsPlace {
        SettingsPlace {
            category: self.settings_cat,
            sub: self.settings_sub,
            output: self.settings_output.clone().filter(|_| self.settings_sub == Some(prefs_view::Sub::OneOutput)),
        }
    }

    /// Open a settings page from somewhere else in the program: one step in the history.
    pub(super) fn open_settings(&mut self, category: SettingsCategory, sub: Option<prefs_view::Sub>) {
        self.remember_page();
        self.history_restoring = true;
        self.update_inner(Message::Navigate(Nav::Settings));
        self.update_inner(Message::SettingsCategory(category));
        if let Some(sub) = sub {
            self.update_inner(Message::Prefs(prefs_view::Msg::Open(sub)));
        }
        self.history_restoring = false;
        if self.history_back.last() == Some(&self.page_state()) {
            self.history_back.pop();
        }
    }

    pub(super) fn navigate_back(&mut self) {
        // A page inside a settings category goes up to the category, and Forward returns to it.
        if self.nav == Nav::Settings && self.settings_sub.is_some() && !self.sub_page_open() {
            let here = self.page_state();
            self.prefs_update(prefs_view::Msg::Back);
            if self.history_back.last() == Some(&self.page_state()) {
                self.history_back.pop();
            }
            self.history_forward.push(here);
        } else if let Some(previous) = self.history_back.pop() {
            let here = self.page_state();
            self.history_forward.push(here);
            self.restore_page(previous);
        } else if self.all_page.take().is_some() {
            // (the page below it stays; a search shows the first of each again)
            self.search_now();
        } else if self.nav == Nav::Profile && self.people_page.take().is_some() {
            // (the profile it was reached from stays)
        } else if self.sub_page_open() && self.album_page.take().is_none() & self.playlist_page.take().is_none() {
            self.artist_page = None;
        }
    }

    pub(super) fn navigate_forward(&mut self) {
        if let Some(next) = self.history_forward.pop() {
            let here = self.page_state();
            self.history_back.push(here);
            self.restore_page(next);
        }
    }

    /// What ends with the page that was left: a shortcut waiting for its key would be bound to the next key pressed
    /// elsewhere, and a playlist tile that is gone never says the pointer left, so a later drag would still drop on it.
    pub(super) fn left_page(&mut self) {
        self.key_capture = None;
        self.hover_playlist = None;
    }

    /// Put the chosen theme in use.
    pub(super) fn apply_theme(&mut self) {
        let theme = ui::palette::of(self.theme, self.theme_light, &self.own_theme);
        ui::palette::put_in_use(theme);
        self.toolkit_theme = toolkit_theme(theme);
        // Pictures drawn in the theme's colours are drawn again, and the accent moves to the new theme's.
        self.logos.borrow_mut().clear();
        self.accent = default_accent();
        self.accent_target = self.accent;
    }

    /// Show the page that is open from this far down, as soon as it has been laid out.
    pub(super) fn scroll_page(&mut self, y: f32) {
        self.page_scroll = y;
        self.tasks.push(iced::widget::operation::scroll_to(page_scroll_id(), scrollable::AbsoluteOffset { x: 0.0, y }));
    }

    /// Note the current page before moving to another one.
    pub(super) fn remember_page(&mut self) {
        // The user goes somewhere: a page asked for before is no longer wanted.
        self.page_request += 1;
        // A song row that leaves the screen with the pointer on it never says the pointer left; a press on the next
        // page must not pick up that song (it would start a song drag from an album tile).
        self.hover_song = None;
        if self.history_restoring {
            return;
        }
        // The user went somewhere: the page of last time is not brought back over it.
        self.return_to = None;
        let here = self.page_state();
        if self.history_back.last() != Some(&here) {
            self.history_back.push(here);
            if self.history_back.len() > 50 {
                self.history_back.remove(0);
            }
        }
        self.history_forward.clear();
    }

    /// Open the page that was left, once there is a library to show it. What has left the library since is left out.
    pub(super) fn open_last_page(&mut self, last: settings::LastPage) {
        let Some(lib) = self.library.clone() else { return };
        let mut page = page_from(&last);
        let gone = match &page.overlay {
            Some(Overlay::Album(id)) => lib.album_detail(id).is_none(),
            Some(Overlay::Playlist(id)) => id != FAVOURITES_ID && !self.playlists.iter().any(|p| p.id == *id),
            _ => false,
        };
        if gone {
            page.overlay = None;
        }
        if page.artist.as_ref().is_some_and(|(id, _)| !lib.artists.iter().any(|a| a.id == *id)) {
            page.artist = None;
        }
        if page != self.page_state() {
            self.restore_page(page);
        }
    }

    /// Go to a remembered page without adding it to the history.
    pub(super) fn restore_page(&mut self, page: PageState) {
        self.hover_song = None;
        self.history_restoring = true;
        self.page_request += 1;
        let search_only = !page.search.trim().is_empty() && page.overlay.is_none() && page.artist.is_none();
        let found_page = matches!(page.overlay, Some(Overlay::All(kind)) if kind.is_found());
        self.all_page = None;
        self.update_inner(Message::Navigate(page.nav));
        if let Some(place) = page.settings {
            self.update_inner(Message::SettingsCategory(place.category));
            if let Some(sub) = place.sub {
                self.update_inner(Message::Prefs(prefs_view::Msg::Open(sub)));
                self.settings_cat = place.category;
            }
            if place.output.is_some() {
                self.settings_output = place.output;
            }
        }
        if let Some(person) = page.person.clone() {
            self.viewed_user = Some(person);
            self.viewed_profile = None;
            self.viewed_ms = 0;
            self.load_viewed_user();
        }
        self.people_page = page.people;
        if !page.search.trim().is_empty() {
            self.search_open[SearchBox::Library.index()] = true;
            self.update_inner(Message::SearchInput(page.search.clone()));
        }
        if let Some((id, name)) = page.artist {
            self.update_inner(Message::ShowArtist(id, name));
        } else if let Some(genre) = page.genre {
            self.update_inner(Message::ShowGenre(Some(genre)));
        } else if page.nav == Nav::Genres {
            // The list of genres: leave the genre that was open when going back.
            self.update_inner(Message::ShowGenre(None));
        }
        // (after the pages above, which start their lists over)
        self.albums_shown = page.albums_shown.max(PAGE_ALBUMS);
        self.artists_shown = page.artists_shown.max(PAGE_ARTISTS);
        self.request_covers();
        match page.overlay {
            Some(Overlay::Album(id)) => self.update_inner(Message::OpenAlbumPage(id)),
            Some(Overlay::Playlist(id)) => self.update_inner(Message::OpenPlaylistPage(id)),
            Some(Overlay::All(kind)) => {
                self.all_page = Some(kind);
                if kind.is_found() {
                    self.found_shown = kind.found_page();
                    self.search_now();
                }
            }
            None => {}
        }
        self.history_restoring = false;
        self.page_scroll = page.scroll;
        // Search results arrive later: the page is scrolled once they are there.
        self.pending_scroll = (search_only || found_page).then_some(page.scroll);
        self.tasks.push(iced::widget::operation::scroll_to(page_scroll_id(), scrollable::AbsoluteOffset { x: 0.0, y: page.scroll }));
    }

    /// The whole width of the middle section (inside the Edit Mode frame, if any).
    pub(super) fn page_width(&self) -> f32 {
        let w = self.middle_rect().map_or(self.window.width, |r| r.width);
        w.max(size::PAGE_FLOOR_W)
    }

    pub(super) fn page_content_width(&self) -> f32 {
        (self.page_width() - 2.0 * (stroke::HAIRLINE + space::XL)).max(size::PAGE_FLOOR_W)
    }
}
