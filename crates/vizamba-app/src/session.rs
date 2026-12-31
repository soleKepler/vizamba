//! Applying settings, connecting, the window, tray, media controls and saving the place.

use super::*;

impl App {
    /// Take over what was saved: layout (made safe), shortcuts, playback options.
    pub(super) fn apply_settings(&mut self, s: settings::Settings) {
        self.layout = s.layout().sanitized(Size::new(1280.0, 800.0));
        if s.lyrics_open && !self.layout.has(Item::Lyrics) {
            self.layout.add(Item::Lyrics);
        }
        self.keymap = Keymap::with_overrides(s.keymap.iter().map(String::as_str));
        self.crossfade = s.crossfade.min(CROSSFADE_OPTIONS.len() - 1);
        self.gap_ms = s.gap_ms.min(GAP_MAX_MS);
        self.gap_text = gap_words(self.gap_ms);
        self.keep_playing_on_device_loss = s.keep_playing_on_device_loss;
        self.replay_gain = s.replay_gain.min(REPLAYGAIN_MODES.len() - 1);
        self.volume = s.volume.clamp(0.0, 1.0);
        self.close_to_tray = s.close_to_tray;
        self.custom_title = s.custom_title_bar;
        self.desktop_entry = s.desktop_entry;
        self.sync_desktop();
        self.auto_update = s.auto_update;
        self.cache_limit_mb = if s.cache_limit_mb == 0 { 2048 } else { s.cache_limit_mb };
        self.accent_from_cover = s.accent_from_cover;
        self.motion = s.background_motion;
        self.set_animations(s.animations);
        self.set_pointer_light(s.pointer_light);
        self.set_pointer_accent(s.pointer_accent);
        self.pet = s.pet;
        self.pet_kind = motion::pet::Kind::from_id(&s.pet_kind);
        (self.pet_size, self.pet_speed, self.pet_distance) = (s.pet_size.min(2), s.pet_speed.min(2), s.pet_distance.min(2));
        self.load_own_pet(s.pet_own_frames);
        self.prefs = s.prefs.clone().checked();
        upkeep_view::set_log_level(self.prefs.detailed_log);
        self.kept_custom = self.prefs.kept_kbps > 0 && !vizamba_core::download::BITRATES.contains(&self.prefs.kept_kbps);
        if let Some(dir) = &self.prefs.cache_dir {
            self.cache_dir = dir.into();
        }
        if !self.prefs.keep_covers {
            clear_folder(&self.cover_dir);
        }
        download::set_quality(self.prefs.stream_kbps, self.prefs.kept_kbps, self.prefs.converted_mp3);
        self.bar_motion = glow::BarMotion::ALL[s.bar_motion.min(glow::BarMotion::ALL.len() - 1)];
        self.home_albums = s.home_albums;
        self.home_cards = s.home_cards;
        self.animated_covers = s.animated_covers;
        self.lyric_size = s.lyric_size.min(ui::theme::lyrics::SIZES.len() - 1);
        self.lyric_gap = s.lyric_gap.min(ui::theme::lyrics::GAPS.len() - 1);
        self.lyric_line_height = s.lyric_line_height.min(ui::theme::lyrics::LINE_HEIGHTS.len() - 1);
        self.lyric_bold = s.lyric_bold;
        self.lyric_jump_plays = s.lyric_jump_plays;
        self.lyric_karaoke = s.lyric_karaoke;
        self.karaoke_dsp = s.lyric_vizamba;
        self.online_server_bio = s.online_server_bio;
        self.online_wikipedia = s.online_wikipedia;
        self.online_audiodb = s.online_audiodb;
        self.online_lrclib = s.online_lrclib;
        (self.fill_server, self.fill_web, self.lyrics_ahead) = (s.fill_server.min(2), s.fill_web.min(2), s.lyrics_ahead);
        (self.fill_running, self.fill_quiet_songs) = (s.fill_running.min(2), s.fill_quiet_songs);
        self.fill_parts = s.fill_parts;
        self.fill_later = s.fill_later;
        self.lyric_full_queue = s.lyric_full_queue;
        self.lyric_queue_left = s.lyric_queue_left;
        self.full_viz = s.full_visualizer;
        self.fq_open_t = if s.lyric_full_queue { 1.0 } else { 0.0 };
        self.dock_item = if Self::dock_items().contains(&s.dock_item) { s.dock_item } else { Item::Equalizer };
        self.dock_size = s.dock_size.min(size::DOCK_SIZES.len() - 1);
        self.dock_visible = s.dock_visible;
        self.dock_bg = s.dock_bg.min(2);
        self.dock_auto_hide = s.dock_auto_hide;
        self.dock_close_outside = s.dock_close_outside;
        self.dock_fx = if s.dock_fx > 0.5 { 1.0 } else { 0.0 };
        self.dock_fy = if s.dock_fy > 0.5 { 1.0 } else { 0.0 };
        self.avoided = s.avoided.clone();
        self.avoid_play = s.avoid_play.min(2);
        self.avoid_remove = s.avoid_remove.min(2);
        self.avoid_search = s.avoid_search;
        self.avoid_search_note = s.avoid_search_note;
        self.zoom = s.zoom.clamp(ui::theme::zoom::MIN, ui::theme::zoom::MAX);
        self.viz_kind = viz::Kind::from_index(s.visualizer);
        self.eq_on = s.eq_on;
        self.eq_gains = equalizer::gains_array(&s.eq_gains);
        self.eq_profiles = s.eq_profiles.clone();
        self.auto_scale = s.auto_scale;
        self.logo_accent = s.logo_accent;
        self.theme = s.theme;
        self.theme_light = s.theme_light;
        self.own_theme = s.own_theme;
        // A settings file from before named themes: its one own theme becomes the first.
        self.own_themes = if s.own_themes.is_empty() { vec![settings::NamedOwn { name: i18n::tr("My theme").to_string(), own: s.own_theme }] } else { s.own_themes.clone() };
        self.own_index = s.own_index.min(self.own_themes.len() - 1);
        self.own_applied = self.own_index;
        self.apply_theme();
        self.show_remaining = s.show_remaining;
        self.lyrics_index_on = s.lyrics_index;
        self.share_activity = s.share_activity;
        self.show_devices = s.show_devices;
        self.cast_scan = s.cast_scan;
        self.device_name = s.device_name.clone();
        self.device_id = if s.device_id.is_empty() { vizamba_core::activity::new_device_id() } else { s.device_id.clone() };
        self.activity_service = s.activity_service.clone();
        self.activity_only_following = s.activity_only_following;
        self.activity_input = s.activity_service.clone();
        self.library_sync = autosync::valid(s.library_sync);
        self.language = s.language.as_deref().and_then(i18n::Language::from_code).unwrap_or_else(i18n::Language::from_system);
        i18n::set(self.language);
        self.welcomed = s.welcomed;
        self.edit_tip_seen = s.edit_tip_seen;
        self.tray_hint_seen = s.tray_hint_seen;
        (self.support.on, self.support.since, self.support.asked) = (s.support_reminder, s.support_since, s.support_asked);
        self.setup_later = s.setup_later;
        (self.mixes.asked, self.mixes.pinned) = (s.mixes_asked_for.clone(), s.mixes_pinned.clone());
        // (Before, one answer was kept for every login: it counts for the one in use then.)
        if s.mixes_asked && self.mixes.asked.is_empty() && !s.server_url.is_empty() {
            self.mixes.asked.push(mixes_view::login_key(&s.server_user, &s.server_url));
        }
        self.local_folder = s.local_folder.as_deref().map(local_path);
        self.local_included = s.local_included;
        self.local_label = s.local_label;
        if opens_on_local(self.setup_later, self.server.is_some(), self.local_folder.is_some()) {
            self.nav = Nav::Local;
        } else {
            self.return_to = Some(s.last_page.clone());
        }
        self.mini_full = s.mini_full;
        self.mini_compact = s.mini_compact;
        self.home_layout = s.home.clone().sanitized();
        if self.server_url.is_empty() {
            self.server_url = s.server_url.clone();
            self.server_user = s.server_user.clone();
            self.server_kind = ServerKind::parse(&s.server_kind);
        }
        self.form.url = s.server_url.clone();
        self.form.user = s.server_user.clone();
        // A saved login is of a known kind; a new one is found out.
        self.form.kind = if s.server_url.is_empty() { KindChoice::Auto } else { KindChoice::of(ServerKind::parse(&s.server_kind)) };
        self.ignore_env_login = s.ignore_env_login;
        self.saved = self.snapshot();
    }

    /// Everything worth remembering, as it is now.
    pub(super) fn snapshot(&self) -> settings::Settings {
        let mut s = self.saved.clone();
        s.set_layout(Layout { top_inset: 0.0, ..self.whole_layout() });
        s.lyrics_open = self.lyrics_open();
        s.lyric_size = self.lyric_size;
        s.lyric_gap = self.lyric_gap;
        s.lyric_line_height = self.lyric_line_height;
        s.lyric_bold = self.lyric_bold;
        s.lyric_jump_plays = self.lyric_jump_plays;
        s.lyric_karaoke = self.lyric_karaoke;
        s.lyric_vizamba = self.karaoke_dsp;
        s.online_server_bio = self.online_server_bio;
        s.online_wikipedia = self.online_wikipedia;
        s.online_audiodb = self.online_audiodb;
        s.online_lrclib = self.online_lrclib;
        (s.fill_server, s.fill_web, s.lyrics_ahead) = (self.fill_server, self.fill_web, self.lyrics_ahead);
        (s.fill_running, s.fill_quiet_songs) = (self.fill_running, self.fill_quiet_songs);
        s.fill_parts = self.fill_parts;
        s.fill_later = self.fill_later;
        s.lyric_full_queue = self.lyric_full_queue;
        s.lyric_queue_left = self.lyric_queue_left;
        s.full_visualizer = self.full_viz;
        s.dock_item = self.dock_item;
        s.dock_size = self.dock_size;
        s.dock_visible = self.dock_visible;
        s.dock_bg = self.dock_bg;
        s.dock_auto_hide = self.dock_auto_hide;
        s.dock_close_outside = self.dock_close_outside;
        s.dock_fx = self.dock_corner().0;
        s.dock_fy = if self.dock_fy > 0.5 { 1.0 } else { 0.0 };
        s.avoided = self.avoided.clone();
        s.avoid_play = self.avoid_play;
        s.avoid_remove = self.avoid_remove;
        s.avoid_search = self.avoid_search;
        s.avoid_search_note = self.avoid_search_note;
        s.zoom = self.zoom;
        s.visualizer = self.viz_kind.index();
        s.eq_on = self.eq_on;
        s.eq_gains = self.eq_gains.to_vec();
        s.eq_profiles = self.eq_profiles.clone();
        s.auto_scale = self.auto_scale;
        s.logo_accent = self.logo_accent;
        s.theme = self.theme;
        s.theme_light = self.theme_light;
        s.own_theme = self.own_theme;
        s.own_themes = self.own_themes.clone();
        s.own_index = self.own_applied;
        s.show_remaining = self.show_remaining;
        s.lyrics_index = self.lyrics_index_on;
        s.share_activity = self.share_activity;
        s.show_devices = self.show_devices;
        s.cast_scan = self.cast_scan;
        s.device_name = self.device_name.clone();
        s.device_id = self.device_id.clone();
        s.activity_service = self.activity_service.clone();
        s.activity_only_following = self.activity_only_following;
        s.library_sync = self.library_sync;
        s.language = Some(self.language.code().to_string());
        s.welcomed = self.welcomed;
        s.edit_tip_seen = self.edit_tip_seen;
        s.tray_hint_seen = self.tray_hint_seen;
        (s.support_reminder, s.support_since, s.support_asked) = (self.support.on, self.support.since, self.support.asked);
        s.setup_later = self.setup_later;
        (s.mixes_asked, s.mixes_pinned) = (!self.mixes.asked.is_empty(), self.mixes.pinned.clone());
        s.mixes_asked_for = self.mixes.asked.clone();
        // Until last time's page is open it stays the one kept (quitting early must not turn it into Home).
        s.last_page = self.return_to.clone().unwrap_or_else(|| last_page_of(&self.page_state()));
        s.local_folder = self.local_folder.as_deref().map(kept_path);
        s.local_included = self.local_included;
        s.local_label = self.local_label;
        s.mini_full = self.mini_full;
        s.mini_compact = self.mini_compact;
        s.home = self.home_layout.clone();
        s.keymap = self.keymap.to_lines();
        s.crossfade = self.crossfade;
        s.gap_ms = self.gap_ms;
        s.keep_playing_on_device_loss = self.keep_playing_on_device_loss;
        s.replay_gain = self.replay_gain;
        // While a speaker plays, the slider shows its volume; this computer's own is the one kept.
        s.volume = self.own_volume();
        s.close_to_tray = self.close_to_tray;
        s.custom_title_bar = self.custom_title;
        s.desktop_entry = self.desktop_entry;
        s.auto_update = self.auto_update;
        s.cache_limit_mb = self.cache_limit_mb;
        s.accent_from_cover = self.accent_from_cover;
        s.background_motion = self.motion;
        s.animations = self.animations;
        s.pointer_light = self.pointer_light;
        s.pointer_accent = self.pointer_accent;
        s.pet = self.pet;
        s.pet_kind = self.pet_kind.id().into();
        (s.pet_size, s.pet_speed, s.pet_distance) = (self.pet_size, self.pet_speed, self.pet_distance);
        s.pet_own_frames = self.pet_own.filter(|i| i.strip).map_or(0, |i| i.frames);
        s.prefs = self.prefs.clone();
        s.bar_motion = glow::BarMotion::ALL.iter().position(|m| *m == self.bar_motion).unwrap_or(0);
        s.home_albums = self.home_albums;
        s.home_cards = self.home_cards;
        s.animated_covers = self.animated_covers;
        s.server_url = self.server_url.clone();
        s.server_user = self.server_user.clone();
        s.server_kind = self.server_kind.as_str().into();
        s.ignore_env_login = self.ignore_env_login;
        s
    }

    /// Draws the sign-in code again for the login and the choice of including the Activity service.
    pub(super) fn rebuild_phone_qr(&mut self) {
        let (url, user, activity) = (self.server_url.clone(), self.server_user.clone(), self.activity_service.clone());
        let Some(q) = &mut self.phone_qr else { return };
        let payload = phoneqr::payload(&url, &user, &q.password.0, (q.with_activity && !activity.is_empty()).then_some(activity.as_str()));
        // Dark on light in every theme, so a camera can always read it.
        let ink = ui::palette::VIZAMBA.bg_base.into_rgba8();
        let paper = ui::palette::VIZAMBA.text_primary.into_rgba8();
        q.image = phoneqr::image(&payload, 8, ink, paper).map(|(w, h, px)| iced::widget::image::Handle::from_rgba(w, h, px));
    }

    /// Use the server and login remembered from an earlier session (password from the keyring).
    pub(super) fn connect_from_saved(&mut self) {
        if self.server_url.is_empty() || self.server_user.is_empty() {
            return;
        }
        if let Some(pass) = credentials::load(&self.server_url, &self.server_user) {
            self.server = Client::with_kind(self.server_kind, &self.server_url, &self.server_user, &pass).ok().map(Arc::new);
            if self.nav == Nav::Radio && !self.can(Feature::InternetRadio) {
                self.nav = Nav::Home;
            }
        }
    }

    /// Begin using the current server: show the local library, sync if needed, and ask
    /// for the newest albums.
    pub(super) fn start_server_session(&mut self) {
        let Some(client) = self.server.clone() else { return };
        if let Some(storage) = &self.storage {
            let known = storage.library().library_url().ok().flatten();
            if known.as_deref() != Some(self.server_url.as_str()) {
                // A different server: its library must not mix with the old one.
                storage.discard_sync_stage();
                let _ = storage.library().clear();
                let _ = storage.library().set_library_url(&self.server_url);
                self.library = None;
                // A sync still running was for the server left behind.
                self.sync_gen += 1;
                self.syncing = false;
                // What was on screen belongs to the old server: its ids must not be sent to the new one.
                self.albums.clear();
                self.recent_all.clear();
                self.frequent.clear();
                self.newest_added.clear();
                self.playlists.clear();
                self.favourites.clear();
                self.offline_wanted.clear();
                self.home_data = home::HomeData::default();
                self.album_page = None;
                self.playlist_page = None;
                self.all_page = None;
                self.artist_page = None;
                self.lyrics_fails.clear();
                self.activity.clear();
                self.activity_heard = false;
                // Another server: a queue kept from before a party belonged to the old one.
                self.party_engine.saved_queue = None;
                self.rebuild_activity_client();
                self.seen_users.clear();
                self.fill_leave();
                self.avatar = None;
                self.avatar_asked = false;
            }
        }
        self.prune_caches();
        // Another server (or the same again): whether it holds smart playlists is asked afresh.
        self.smart_forget();
        self.smart_probe();
        self.load_and_maybe_sync();
        self.server_status = i18n::tr("Connecting…").into();
        // With the server out of reach both of these fail: they say the same words, so neither hides the other's.
        let address = self.server_url.clone();
        let (c2, at) = (client.clone(), address.clone());
        self.spawn(async move {
            let result = async {
                let starred = c2.starred().await?;
                let playlists = c2.playlists().await?;
                Ok::<_, vizamba_core::subsonic::Error>((starred, playlists))
            }
            .await;
            Message::Collections(result.map_err(|e| reach_view::failure_words(e, &at)))
        });
        self.spawn(async move {
            let result = async {
                let info = client.ping().await?;
                let albums = client.album_page(AlbumListKind::Newest, home::CAROUSEL_ITEMS as u32, 0).await?;
                let status = format!("{} {}", info.server_type.as_deref().unwrap_or("server"), info.server_version.as_deref().unwrap_or(""));
                Ok::<_, vizamba_core::subsonic::Error>((status, albums))
            }
            .await;
            Message::ServerReady(result.map_err(|e| reach_view::failure_words(e, &address)))
        });
        self.resume_offline_downloads();
    }

    /// Ask the server for its newest albums again (after a library sync).
    pub(super) fn refresh_newest(&self) {
        if let Some(client) = self.server.clone() {
            let url = self.server_url.clone();
            self.spawn(async move { Message::NewestLoaded(url, client.album_page(AlbumListKind::Newest, home::CAROUSEL_ITEMS as u32, 0).await.map_err(|e| e.to_string())) });
        }
    }

    /// Download again whatever is kept offline but is not on disk (a download that was cut off by
    /// quitting, or that failed): kept albums and songs finish by themselves.
    pub(super) fn start_update_download(&mut self, release: update::Release, install: bool) {
        let progress = std::sync::Arc::new(update::Progress::new());
        self.update = UpdateState::Downloading(release.clone(), install, progress.clone());
        let dir = self.updates_dir();
        let tx = self.jobs.clone();
        let work = async move {
            let result = async {
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let name = std::path::Path::new(&release.file_name).file_name().ok_or(i18n::tr("the update has no file name"))?.to_owned();
                let file = dir.join(name);
                update::download_tracked(&update::client(), &release, &file, APP_VERSION, &progress).await.map_err(|e| e.to_string())?;
                Ok::<_, String>(file)
            }
            .await;
            let _ = tx.send(Message::UpdateDownloaded(release, install, result));
        };
        self.update_abort = Some(runtime().spawn(work).abort_handle());
    }

    /// Whether restarting now would cut the music off.
    pub(super) fn music_plays(&self) -> bool {
        self.player.is_some() && self.queue.current().is_some() && !(self.paused || self.finished)
    }

    /// The page that was asked for is the one that is open: say so on the thing that was clicked (the pointer is on it).
    pub(super) fn already_here(&mut self) {
        self.page_request += 1;
        self.pin_notice = Some((i18n::tr("You are already on this page.").to_string(), self.cursor, now_ms()));
    }

    pub(super) fn resume_offline_downloads(&mut self) {
        let missing: Vec<(String, Option<String>)> =
            self.offline.iter().flat_map(|o| o.songs.iter()).filter(|(id, _)| !self.offline_ready.contains(id)).cloned().collect();
        for (id, suffix) in missing {
            self.cache_song(&id, suffix.as_deref());
        }
        self.pump_downloads();
    }

    /// The height of the window's own title bar (0 when the system draws it).
    pub(super) fn chrome(&self) -> f32 {
        if self.custom_title { size::TITLE_BAR_H + stroke::HAIRLINE } else { 0.0 }
    }

    /// The size of what the app draws below the title bar, at this scale.
    pub(super) fn drawn(&self, scale: f32) -> Size {
        Size::new(self.phys.width / scale, (self.phys.height / scale - self.chrome()).max(0.0))
    }

    pub(super) fn scale(&self) -> f32 {
        use ui::theme::zoom as z;
        let auto = if self.auto_scale { Self::auto_scale_for(self.phys) } else { 1.0 };
        let fits = (self.phys.width / MIN_WINDOW.0).min(self.phys.height / (MIN_WINDOW.1 + self.chrome()));
        (self.zoom * auto).min(fits.max(z::MIN))
    }

    pub(super) fn auto_scale_for(phys: Size) -> f32 {
        use ui::theme::zoom as z;
        let area = (phys.width / z::REF_W * phys.height / z::REF_H).max(0.0).sqrt();
        ((area.min(z::AUTO_MAX) / z::AUTO_STEP).floor() * z::AUTO_STEP).max(1.0)
    }

    pub(super) fn scale_for(&self, window: iced::window::Id) -> f32 {
        if Some(window) == self.mini_window {
            return self.zoom;
        }
        let scale = self.scale();
        self.scale_read.set(scale);
        scale
    }

    pub(super) fn rescaled(&mut self, old: f32) {
        let now = self.scale();
        if (now - old).abs() > f32::EPSILON {
            self.window = self.drawn(now);
            self.make_room();
            self.qscroll = self.qscroll.min(self.queue_max_scroll());
            self.lyric_menu = None;
        }
    }

    pub(super) fn set_zoom(&mut self, zoom: f32) {
        use ui::theme::zoom as z;
        let old = self.scale();
        let old_zoom = self.zoom;
        self.zoom = ((zoom.clamp(z::MIN, z::MAX) / z::STEP).round() * z::STEP).clamp(z::MIN, z::MAX);
        self.rescaled(old);
        if self.mini_window.is_some() && self.zoom > 0.0 {
            self.mini_size = Size::new(self.mini_size.width * old_zoom / self.zoom, self.mini_size.height * old_zoom / self.zoom);
        }
        let wanted = self.zoom * if self.auto_scale { Self::auto_scale_for(self.phys) } else { 1.0 };
        let limit = if self.scale() + 0.005 < wanted { i18n::tr(" (the window is too small for more)") } else { "" };
        self.notify_undo(format!("{}{limit}", i18n::trf("Zoom {}%", &[((self.zoom * 100.0).round() as u32).to_string()])), UndoAction::Zoom(old_zoom));
    }

    /// Send the window to the tray, or bring it back. The window really goes away
    /// (the app keeps running and playing); showing opens a new one the same size.
    /// Put the window's keep-above state (`on_top`) into effect: the window level, or on Wayland
    /// the KDE window manager's own setting.
    pub(super) fn apply_on_top(&mut self) {
        let on = self.on_top;
        if on_wayland() {
            self.spawn(async move {
                let ok = tokio::task::spawn_blocking(move || keep_above::set(on, keep_above::Scope::Main)).await.unwrap_or(false);
                Message::KeepAboveDone(on, ok)
            });
        } else if let Some(id) = self.window_id {
            let level = if on { iced::window::Level::AlwaysOnTop } else { iced::window::Level::Normal };
            self.tasks.push(iced::window::set_level(id, level));
        }
    }

    pub(super) fn toggle_window(&mut self) {
        match self.window_id.take() {
            Some(id) => self.tasks.push(iced::window::close(id)),
            None => {
                let (id, open) = iced::window::open(window_settings(self.window, self.custom_title));
                self.window_id = Some(id);
                // A window that went to the tray maximized comes back so; the pin is put on it again.
                let maximized = std::mem::take(&mut self.maximized);
                self.tasks.push(open.then(move |id| {
                    let again = if maximized { iced::window::maximize(id, true) } else { Task::none() };
                    Task::batch([iced::window::scale_factor(id).map(Message::ScreenScale), window_handle(id), again])
                }));
                if self.on_top {
                    self.apply_on_top();
                }
            }
        }
    }

    /// The window leaves for the tray; the hint does not wait there for its return.
    pub(super) fn hide_to_tray(&mut self) {
        if matches!(self.dialog, Some(Dialog::TrayHint)) {
            self.dialog = None;
        }
        if self.window_id.is_some() {
            self.toggle_window();
        }
    }

    /// Save what is pending and leave.
    pub(super) fn quit(&mut self) {
        // Writes still waiting go first, so the final queue below is the last word.
        db_flush();
        if let Some(s) = &self.storage {
            let _ = s.queue().save(&self.kept_snapshot());
        }
        let now = self.snapshot();
        let _ = settings::save(&self.settings_path, &now);
        if !self.prefs.keep_covers {
            clear_folder(&self.cover_dir);
        }
        let exit = self.exit_task();
        self.tasks.push(exit);
    }

    /// Keep the tray's menu and tooltip in step with the player.
    pub(super) fn sync_tray(&mut self) {
        let Some(tray) = &self.tray else { return };
        let playing = self.button_shows_pause();
        let song = self.queue.current().map(|id| self.queue_entry(self.queue.position_of(id).unwrap_or(0)).0).unwrap_or_default();
        if (playing, song.clone()) != self.tray_sent {
            tray.set(playing, &song);
            self.tray_sent = (playing, song);
        }
    }

    /// Tell the desktop what plays and whether it is paused, when that changed.
    pub(super) fn sync_thumbbar(&mut self) {
        let current = self.queue.current();
        let song = current.and_then(|id| self.queue.meta(id)).and_then(|m| m.id.clone());
        let state = thumbbar::State {
            has_song: current.is_some() && self.player.is_some(),
            has_next: self.bar_has_next(),
            playing: self.player.is_some() && current.is_some() && self.shows_pause(),
            can_favourite: song.as_deref().is_some_and(|s| can_star(s, self.server.is_some())),
            favourite: song.as_ref().is_some_and(|s| self.favourites.contains(s)),
        };
        if state != self.thumb_sent {
            self.thumb_sent = state;
            thumbbar::update(state);
        }
    }

    pub(super) fn sync_media(&mut self) {
        if self.media.is_none() {
            return;
        }
        let current = self.queue.current();
        let playing = self.player.is_some() && current.is_some() && !(self.paused || self.finished);
        let changed = current != self.media_sent.0 || playing != self.media_sent.1;
        let length_changed = (self.duration - self.media_sent.2).abs() > 0.5;
        if !(changed || length_changed || self.media_dirty > 0) {
            return;
        }
        let meta = current.and_then(|id| {
            let t = self.queue.get(id)?;
            let m = self.queue.meta(id);
            let title = m.map(|m| m.title.clone()).or_else(|| t.path.file_stem().map(|s| s.to_string_lossy().into_owned()))?;
            let cover = m
                .and_then(|m| m.cover_art.as_deref())
                .map(|c| self.cover_file(c))
                .filter(|p| p.exists())
                .map(|p| format!("file://{}", p.display()));
            Some((title, m.and_then(|m| m.artist.clone()), m.and_then(|m| m.album.clone()), cover))
        });
        let (position, duration) = (Duration::from_secs_f64(self.position.max(0.0)), self.duration);
        if let Some(media) = &mut self.media {
            if let Some((title, artist, album, cover)) = &meta {
                if changed && current != self.media_sent.0 || length_changed {
                    media.set_track(title, artist.as_deref(), album.as_deref(), cover.as_deref(), (duration > 0.0).then(|| Duration::from_secs_f64(duration)));
                }
            }
            media.set_state(if current.is_some() { Some(playing) } else { None }, position);
        }
        self.media_sent = (current, playing, self.duration);
        self.media_dirty = self.media_dirty.saturating_sub(1);
    }

    /// Where updates are downloaded to, and cleaned out at every start: in the program's own cache folder, beside the covers.
    /// Never beside the songs, which the user can put next to files of their own.
    pub(super) fn updates_dir(&self) -> std::path::PathBuf {
        self.cover_dir.with_file_name("updates")
    }

    /// Where a cover picture lives in the cache.
    pub(super) fn cover_file(&self, id: &str) -> std::path::PathBuf {
        let clean = download::safe_file_stem(id);
        self.cover_dir.join(format!("{clean}.img"))
    }

    /// Write settings once a change has settled.
    pub(super) fn maybe_save(&mut self) {
        // Twice a second is often enough for something saved after it has rested; the tick comes ten times.
        if self.save_looked.is_some_and(|at| at.elapsed() < SETTINGS_LOOK) {
            return;
        }
        self.save_looked = Some(Instant::now());
        let now = self.snapshot();
        // (What could not be written, on a full disk say, is tried again.)
        let failed = SAVE_FAILED.load(std::sync::atomic::Ordering::Relaxed);
        if now == self.saved && !failed {
            self.pending_save = None;
            return;
        }
        match &self.pending_save {
            Some((p, since)) if *p == now => {
                // (Nothing new, only a write that did not work: tried now and then, not over and over.)
                if since.elapsed() > if now == self.saved { SAVE_AGAIN } else { Duration::from_millis(800) } {
                    // On the writer thread: waiting for the disk must not hold the window.
                    let (path, written) = (self.settings_path.clone(), now.clone());
                    db_write(move || {
                        let result = settings::save(&path, &written);
                        let failed_before = SAVE_FAILED.swap(result.is_err(), std::sync::atomic::Ordering::Relaxed);
                        // (Said once, not at every new try.)
                        if let (Err(e), false) = (result, failed_before) {
                            eprintln!("could not save the settings: {e}");
                        }
                    });
                    self.saved = now;
                    self.pending_save = None;
                }
            }
            _ => self.pending_save = Some((now, Instant::now())),
        }
    }

    /// Load the saved current song, paused at the saved position.
    pub(super) fn restore_playback(&mut self, position_ms: u64) {
        let Some(id) = self.queue.current() else { return };
        self.ensure_cached(id);
        let Some(track) = self.queue.get(id).cloned() else { return };
        if !track.path.exists() && !vizamba_audio::growing::part_path(&track.path).exists() {
            // Not on disk and not downloadable now: paused, for the user to start.
            if let Some(p) = &self.player {
                p.set_paused(true);
            }
            self.paused = true;
            self.position = position_ms as f64 / 1000.0;
            self.unstarted = Some((id, position_ms));
            return;
        }
        if let Some(p) = &self.player {
            p.set_paused(true);
            p.play_from(track, Duration::from_millis(position_ms));
        }
        self.paused = true;
        self.position = position_ms as f64 / 1000.0;
        self.preload_next();
    }

    /// The queue as it is saved. In the pause between songs the ended song is behind us: what follows is saved, at its
    /// start, so the program opens there (paused).
    pub(super) fn session_snapshot(&self) -> vizamba_storage::model::QueueSnapshot {
        let mut snap = self.queue.to_snapshot((self.position * 1000.0) as u64);
        // While following a DJ Repeat is off for now: the user's own choice is what is kept.
        if let Some(repeat) = self.repeat_before_party {
            snap.repeat = match repeat {
                Repeat::Off => 0,
                Repeat::All => 1,
                Repeat::One => 2,
            };
        }
        if let Some(next) = self.waiting.and_then(|_| self.queue.peek_next(true)) {
            (snap.current, snap.position_ms) = (Some(next), 0);
        }
        snap
    }

    /// Save the queue a moment after it changed, and the position every few seconds.
    pub(super) fn save_queue(&mut self) {
        let Some(storage) = self.storage.clone() else { return };
        // The start and the end of a pause between songs count as changes: what is saved differs in between.
        let fp = match self.waiting {
            Some(_) => !self.queue.fingerprint(),
            None => self.queue.fingerprint(),
        };
        let position_ms = (self.position * 1000.0) as u64;
        if fp != self.queue_saved {
            match self.queue_pending {
                Some((p, since)) if p == fp => {
                    if since.elapsed() > Duration::from_millis(400) {
                        let snap = self.kept_snapshot();
                        self.queue_saved = fp;
                        self.queue_pending = None;
                        self.position_saved = (Instant::now(), position_ms);
                        db_write(move || {
                            if let Err(e) = storage.queue().save(&snap) {
                                eprintln!("could not save the queue: {e}");
                            }
                        });
                    }
                }
                _ => self.queue_pending = Some((fp, Instant::now())),
            }
        } else if self.queue.current().is_some()
            // The position of a DJ's song says nothing about the listener's own queue.
            && self.own_queue_held().is_none()
            && !(self.paused || self.finished)
            && self.waiting.is_none()
            && self.position_saved.0.elapsed() > Duration::from_secs(5)
        {
            self.position_saved = (Instant::now(), position_ms);
            db_write(move || {
                let _ = storage.queue().save_position(position_ms);
            });
        }
    }
}
