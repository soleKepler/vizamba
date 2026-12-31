//! Starting the program: the state it begins with.

use super::*;

impl App {
    pub(super) fn boot() -> (Self, Task<Message>) {
        let mut queue = Queue::new();
        for path in std::env::args().skip(1) {
            queue.add(path.into());
        }
        let (jobs, inbox) = mpsc::channel();
        // A server is configured through the environment for now (Settings comes later).
        let (mut loaded, load_note) = settings::load(&settings::default_path());
        let legacy_pins = std::mem::take(&mut loaded.legacy_pins);
        let env_login = match (env_named("URL"), env_named("USER"), env_named("PASS")) {
            (Ok(url), Ok(user), Ok(pass)) if !loaded.ignore_env_login => Some((url, user, pass)),
            _ => None,
        };
        let env_kind = ServerKind::parse(&env_named("KIND").unwrap_or_else(|_| loaded.server_kind.clone()));
        let server = env_login.as_ref().and_then(|(url, user, pass)| Client::with_kind(env_kind, url, user, pass).ok()).map(Arc::new);
        let cache_root = moved::cache_root();
        let cache_dir = cache_root.join("songs");
        let cover_dir = cache_root.join("covers");
        let mut app = App {
            player: None,
            storage: STORAGE.get().cloned(),
            queue_saved: 0,
            queue_pending: None,
            position_saved: (Instant::now(), 0),
            server_status: if server.is_some() { i18n::tr("Connecting…").into() } else { String::new() },
            connecting: false,
            connect_failed: false,
            server,
            albums: Vec::new(),
            recent_all: Vec::new(),
            newest_added: HashMap::new(),
            library: None,
            songs_shown: PAGE_SONGS,
            found_shown: PAGE_SONGS,
            library_status: String::new(),
            syncing: false,
            sync_progress: None,
            artist_filter: None,
            artist_page: None,
            artists_shown: PAGE_ARTISTS,
            albums_shown: PAGE_ALBUMS,
            genre_filter: None,
            genre_albums: Vec::new(),
            cache_dir,
            cover_dir,
            downloading: HashMap::new(),
            analysing: HashSet::new(),
            covers: HashMap::new(),
            cover_requested: HashSet::new(),
            cover_failed: HashSet::new(),
            artist_no_picture: HashSet::new(),
            full_cover: None,
            backdrop: None,
            backdrop_none: Default::default(),
            inbox,
            jobs,
            pinned: Vec::new(),
            form: ServerForm::default(),
            favourites: HashSet::new(),
            lyrics: HashMap::new(),
            lyrics_requested: HashSet::new(),
            playlists: Vec::new(),
            offline: Vec::new(),
            offline_ready: HashSet::new(),
            offline_wanted: std::collections::VecDeque::new(),
            dialog: None,
            phone_qr: None,
            phone_login: None,
            pending_activity: None,
            dialog_input: String::new(),
            playlist_note: String::new(),
            search: String::new(),
            search_results: None,
            search_open: [false; 5],
            all_page: None,
            lyrics_index: vizamba_storage::LyricsIndex::default(),
            lyrics_known: HashMap::new(),
            lyrics_asked: HashSet::new(),
            lyrics_fails: HashMap::new(),
            lyrics_loaded: false,
            lyrics_fetching: false,
            lyrics_last_ms: 0,
            lyrics_cursor: 0,
            lyric_cards: Vec::new(),
            lyric_query: String::new(),
            lyrics_index_on: true,
            share_activity: true,
            share_telling: Default::default(),
            activity_service: String::new(),
            activity_input: String::new(),
            activity_client: None,
            unshared: Default::default(),
            activity_note: String::new(),
            activity_pushed: None,
            activity_push_ms: 0,
            activity_push_busy: false,
            activity_following: HashSet::new(),
            activity_blocked: Vec::new(),
            activity_only_following: false,
            profile_tab: Default::default(),
            activity_social_ms: 0,
            activity_social_busy: false,
            social_heard: false,
            social_failed: false,
            activity_heard: false,
            reactions_seen_ms: None,
            react_menu: None,
            react_anchors: std::cell::RefCell::new(HashMap::new()),
            menu_user: None,
            chat: Vec::new(),
            suggest_pick: None,
            suggest_at: Point::ORIGIN,
            emoji_pick: None,
            notes: Vec::new(),
            notes_cleared: Vec::new(),
            notes_unread: false,
            notes_open: false,
            emoji_search: String::new(),
            emoji_group: 0,
            emoji_at: Point::ORIGIN,
            chat_ms: 0,
            chat_busy: false,
            activity_note_ok: false,
            activity_built_for: None,
            activity_progress: HashMap::new(),
            viewed_user: None,
            people_page: None,
            activity_followers: Vec::new(),
            viewed_profile: None,
            user_avatars: HashMap::new(),
            avatars_asked: HashMap::new(),
            own_avatar_custom: false,
            pic_edit: None,
            viewed_ms: 0,
            profile_sent_ms: 0,
            chat_notified_id: 0,
            chat_loaded_once: false,
            party: None,
            party_invites: Vec::new(),
            party_ms: 0,
            party_busy: false,
            party_seen: false,
            party_pick: false,
            devices: devices_view::Devices::default(),
            cast: cast_view::Cast::default(),
            cast_scan: false,
            device_id: String::new(),
            device_name: String::new(),
            show_devices: true,
            start_at: None,
            unstarted: None,
            handed_over: false,
            party_invited: HashMap::new(),
            party_driving: false,
            party_tried_ms: 0,
            party_engine: Default::default(),
            party_heard_ms: 0,
            repeat_before_party: None,
            party_key: None,
            party_leader_entry: None,
            activity: Vec::new(),
            activity_ms: 0,
            activity_busy: false,
            activity_error: None,
            seen_users: Vec::new(),
            avatar: None,
            avatar_asked: false,
            pending_seek: None,
            env_login_active: env_login.is_some(),
            server_url: env_login.as_ref().map(|(u, _, _)| u.clone()).unwrap_or_default(),
            server_user: env_login.as_ref().map(|(_, u, _)| u.clone()).unwrap_or_default(),
            server_kind: env_kind,
            tasks: Vec::new(),
            tray: None,
            tray_sent: (false, String::new()),
            window_id: None,
            ignore_env_login: false,
            close_to_tray: false,
            custom_title: true,
            maximized: false,
            title_pressed: false,
            on_top: false,
            desktop_entry: true,
            auto_update: true,
            update_hidden: None,
            update_file: None,
            update_abort: None,
            cache_limit_mb: 2048,
            cache_used: None,
            song_info_gen: 0,
            song_info_lyrics: None,
            update: UpdateState::Idle,
            update_looked: false,
            media: None,
            media_status: String::new(),
            krunner: None,
            krunner_shared: Arc::new(std::sync::Mutex::new(krunner::Shared::default())),
            krunner_library: 0,
            krunner_status: String::new(),
            split_drag: None,
            logos: std::cell::RefCell::new(brand::Cache::default()),
            theme: ui::palette::Style::Vizamba,
            theme_light: false,
            own_theme: ui::palette::Own::default(),
            own_themes: Vec::new(),
            own_index: 0,
            own_applied: 0,
            theme_tab: themes_view::Tab::Colours,
            theme_filter: themes_view::Filter::All,
            picker_open: None,
            picker_hsv: [(0.0, 0.0, 0.0); 3],
            toolkit_theme: Theme::Dark,
            hex_typed: None,
            play_source: None,
            next_source: None,
            play_request: 0,
            page_request: 0,
            viz_kind: viz::Kind::default(),
            eq_on: false,
            eq_gains: [0.0; vizamba_audio::eq::BANDS],
            eq_profiles: Vec::new(),
            eq_chosen: None,
            viz: viz::VizData::default(),
            viz_analyzer: visualizer::Analyzer::new(),
            viz_acc: 0.0,
            pet: false,
            pet_kind: Default::default(),
            pet_size: 1,
            pet_speed: 1,
            pet_distance: 1,
            pet_own: None,
            pet_own_bytes: None,
            screen_scale: 1.0,
            lyrics_stack: None,
            changelog_open: false,
            changelog_versions: HashSet::from([0]),
            changelog_shut: None,
            pins_shut: None,
            media_sent: (None, false, 0.0),
            media_dirty: 0,
            presses: presses::Counter::default(),
            thumb_sent: thumbbar::State::default(),
            settings_path: settings::default_path(),
            saved: settings::Settings::default(),
            pending_save: None,
            save_looked: None,
            scrobbler: Scrobbler::new(),
            scrobble_note: String::new(),
            scrobble_retry: Vec::new(),
            last_tick: Instant::now(),
            // First retry of plays left over from last time comes soon after start.
            last_retry: Instant::now().checked_sub(Duration::from_secs(50)).unwrap_or_else(Instant::now),
            queue,
            error: None,
            nav: Nav::Home,
            accent: default_accent(),
            accent_target: default_accent(),
            cover_accents: HashMap::new(),
            accent_from_cover: true,
            motion: true,
            animations: true,
            pointer_light: true,
            pointer_accent: true,
            bar_motion: glow::BarMotion::Aurora,
            home_albums: Default::default(),
            home_cards: Default::default(),
            edges: HashMap::new(),
            kept_custom: false,
            downloads_paused: false,
            failed_downloads: Vec::new(),
            file_sizes: None,
            output_id: None,
            output_asked_ms: 0,
            output_system: None,
            output_pick: None,
            output_notice: None,
            pick_missed: 0,
            look_draft: Default::default(),
            notice_leave: None,
            settings_search: String::new(),
            settings_search_open: false,
            settings_found: Vec::new(),
            settings_noted: Default::default(),
            arrow_checked: false,
            wheel_rest: 0.0,
            outputs_here: Vec::new(),
            settings_output: None,
            stop_after: false,
            volume: 1.0, // full: ReplayGain already sets the loudness
            position: 0.0,
            duration: 0.0,
            paused: false,
            finished: false,
            dragging: None,
            layout: Layout::default(),
            parked: None,
            edit: false,
            selected: None,
            press: None,
            drag: None,
            cursor: Point::ORIGIN,
            window: Size::new(1280.0, 800.0),
            resizing: None,
            bar_span: None,
            levels: HashMap::new(),
            vocals: HashMap::new(),
            vocals_from: HashMap::new(),
            debug_vocals: std::env::var_os("VIZAMBA_DEBUG_VOCALS").is_some_and(|v| v != "0"),
            scrub_hover: false,
            logo_hover: false,
            logo_t: 0.0,
            fq_tab_t: 0.0,
            dock_item: Item::Equalizer,
            dock_size: 1,
            dock_visible: true,
            dock_bg: 0,
            dock_auto_hide: false,
            dock_close_outside: false,
            dock_fx: 0.0,
            dock_fy: 0.0,
            dock_goal: None,
            dock_press: None,
            dock_avoid: std::rc::Rc::new(clickprobe::Probe::default()),
            dock_shift: iced::Vector::ZERO,
            dock_hide_t: 0.0,
            dock_fade: 1.0,
            dock_open: false,
            dock_options: false,
            dock_t: 0.0,
            dock_open_ms: 0,
            hover_t: 0.0,
            lyric_p: 0.0,
            last_frame: None,
            keymap: Keymap::default(),
            key_capture: None,
            key_conflict: None,
            key_focus: None,
            popup: None,
            qpress: None,
            qthumb: None,
            qwheel_slide: None,
            qwheel_acc: 0.0,
            qwheel_last: None,
            qdrag: None,
            failed_entries: HashSet::new(),
            skip_notice: None,
            deferred_notice: None,
            skip_reasons: Vec::new(),
            device_resume: None,
            device_retry_ms: 0,
            player_opening: None,
            device_judged: true,
            device_was_playing: false,
            keep_playing_on_device_loss: false,
            hover_song: None,
            #[cfg(debug_assertions)]
            debug_size: 0,
            hover_playlist: None,
            song_press: None,
            song_drag: None,
            song_drag_end_ms: 0,
            hover_pin: None,
            pin_press: None,
            pin_drag: None,
            pin_drag_end_ms: 0,
            pins_open: false,
            target_rects: std::rc::Rc::new(std::cell::RefCell::new(HashMap::new())),
            hover_pins: false,
            window_cursor: std::rc::Rc::new(std::cell::Cell::new(Point::ORIGIN)),
            qscroll: 0.0,
            qanim: None,
            row_gap: None,
            row_gap_jump: 0.0,
            qzone: None,
            crossfade: 0,
            replay_gain: 0,
            preamp_db: REPLAYGAIN_TARGET_LUFS - vizamba_audio::REFERENCE_LUFS,
            hold_started: None,
            fast: false,
            album_page: None,
            album_artist: None,
            layout_undo: Vec::new(),
            layout_redo: Vec::new(),
            layout_checkpoint: Layout::default(),
            panel_menu: None,
            song_menu: None,
            link_menu: None,
            adding: HashSet::new(),
            playlist_songs: HashMap::new(),
            playlist_page: None,
            playlist_filter: String::new(),
            albums_filter: String::new(),
            album_filter: String::new(),
            playlist_images: HashMap::new(),
            playlist_dir: data_dir().join("playlist-pictures"),
            artist_dir: data_dir().join("artists"),
            artist_info: None,
            artist_image: None,
            artist_fetching: None,
            artist_auto_tried: HashSet::new(),
            artist_maps: std::cell::RefCell::new(None),
            ratings: HashMap::new(),
            online_server_bio: true,
            online_wikipedia: false,
            online_audiodb: false,
            online_lrclib: false,
            lyrics_online: HashSet::new(),
            lyrics_online_failed: HashSet::new(),
            lyrics_source: HashMap::new(),
            online_lyrics_dir: data_dir().join("lyrics-online"),
            server_lyrics_dir: data_dir().join("lyrics-server"),
            filling: Default::default(),
            mixes: Default::default(),
            discover: Default::default(),
            radio: Default::default(),
            anim_cover: Default::default(),
            animated_covers: false,
            reach: Default::default(),
            smart: Default::default(),
            fill_server: 0,
            fill_web: 0,
            lyrics_ahead: false,
            fill_running: 0,
            fill_parts: 0,
            fill_later: false,
            fill_held: false,
            fill_quiet_songs: 0,
            artist_edit: iced::widget::text_editor::Content::new(),
            playlist_mosaics: HashMap::new(),
            image_choice: None,
            image_to_server: false,
            history_back: Vec::new(),
            return_to: None,
            history_forward: Vec::new(),
            history_restoring: false,
            page_scroll: 0.0,
            pending_scroll: None,
            back_t: 0.0,
            autoscroll: None,
            home_layout: home::HomeLayout::default(),
            home_data: home::HomeData::default(),
            home_generation: 0,
            frequent: Vec::new(),
            carousel_sel: [0; home::CAROUSELS],
            carousel_pos: [0.0; home::CAROUSELS],
            carousel_from: [0.0; home::CAROUSELS],
            carousel_t: [1.0; home::CAROUSELS],
            home_view: Default::default(),
            carousel_press: None,
            settings_cat: SettingsCategory::Playback,
            settings_sub: None,
            prefs: settings::Prefs::default(),
            prefs_typed: None,
            notice: None,
            muted: false,
            boost: false,
            vol_press: None,
            lyrics_tries: HashMap::new(),
            volume_icon_hover: false,
            home_focus: false,
            home_menu: None,
            home_menu_at: Point::ORIGIN,
            home_anim: None,
            home_zone: None,
            home_drag: None,
            home_over: None,
            volume_hover: false,
            volume_edit: None,
            gap_ms: 0,
            gap_text: "0".to_string(),
            waiting: None,
            volume_dragging: false,
            lyrics_full: false,
            lyric_size: 1,
            lyric_gap: 1,
            lyric_line_height: 1,
            lyric_bold: false,
            lyric_jump_plays: true,
            lyric_karaoke: true,
            karaoke_dsp: true,
            tracks: HashMap::new(),
            track_pending: HashSet::new(),
            track_failed: HashSet::new(),
            aligned: HashMap::new(),
            aligned_from: HashMap::new(),
            aligning: HashSet::new(),
            lyric_full_queue: false,
            lyric_queue_left: false,
            full_viz: false,
            avoided: avoid::Avoided::default(),
            avoid_play: 0,
            avoid_remove: 0,
            avoid_search: false,
            avoid_search_note: true,
            avoided_filter: String::new(),
            notice_hover: false,
            pin_notice: None,
            notice_undo: None,
            notice_log: None,
            notice_copied: false,
            notice_song: None,
            notice_open: None,
            disconnect_keep: true,
            notice_invite: None,
            notice_sync: None,
            suggested_songs: HashMap::new(),
            suggested_asked: HashSet::new(),
            undoing: false,
            choice: None,
            zoom: ui::theme::zoom::DEFAULT,
            auto_scale: true,
            logo_accent: false,
            show_remaining: false,
            library_sync: autosync::DEFAULT,
            language: i18n::Language::from_system(),
            welcomed: false,
            edit_tip_seen: false,
            tray_hint_seen: false,
            support: Default::default(),
            setup_later: false,
            local_folder: None,
            local_included: None,
            home_after_scan: false,
            local_label: true,
            local_songs: Vec::new(),
            local_scanning: false,
            local_unreadable: false,
            local_shown: PAGE_SONGS,
            downloaded_shown: PAGE_SONGS,
            sync_notify: false,
            sync_gen: 0,
            sync_detail: None,
            sync_fail_told: false,
            sync_checked_ms: 0,
            sync_tried_s: 0,
            phys: Size::new(1280.0, 800.0),
            scale_read: std::cell::Cell::new(1.0),
            queue_follow: true,
            queue_history: false,
            mini_window: None,
            mini_size: Size::new(size::MINI_LYRICS_W, size::MINI_LYRICS_H),
            mini_full: None,
            mini_compact: None,
            fq_scroll: 0.0,
            fq_press: None,
            fq_drag: None,
            fq_zone: None,
            fq_follow: None,
            fq_anim: None,
            fq_swap: None,
            fq_open_t: 0.0,
            fq_cmd: 0.0,
            fq_detached: false,
            qslide: None,
            lyric_blend: 1.0,
            sample_t: 0.0,
            lyric_menu: None,
            bar_more: None,
            bar_hidden: std::cell::Cell::new(0),
            bar_dots: std::cell::Cell::new(Rectangle::new(Point::ORIGIN, Size::ZERO)),
            popup_t: 1.0,
            last_overlay: Default::default(),
            last_overlay_shown: Default::default(),
            leaving: None,
            leaving_under: false,
            leaving_notice: None,
            leaving_notice_look: NoticeLook { glyph: ph::INFO, left: 0.0, wide: false, buttons: false },
            leaving_update: None,
            lyric_hover: None,
            lyric_picked: None,
            lyric_follow: true,
            lyric_scroll: 0.0,
            lyric_seen: std::cell::Cell::new((0.0, 0.0)),
            open_groups: Vec::new(),
            anim: None,
            zone: None,
            zone_goal: None,
            drop_shown: None,
            drop_cand: None,
            scrub_x: 0.0,
        };
        // First start with the database: copy in what the older versions kept in files.
        if let Some(storage) = &app.storage {
            let report = legacy::import(storage, &data_dir(), &legacy_pins);
            if report != legacy::Report::default() {
                eprintln!("imported from the old files: {report:?}");
            }
            app.pinned = storage.state().pins().unwrap_or_default();
            app.offline = storage.cache().offline_albums().unwrap_or_default();
            app.scrobble_retry =
                storage.state().pending_scrobbles().unwrap_or_default().into_iter().map(|p| (p.song_id, p.started_ms as i64)).collect();
        }
        // A chosen cache folder inside the old cache moved with it.
        if let Some(dir) = loaded.prefs.cache_dir.as_ref().and_then(|d| moved::repointed(d.as_ref())) {
            loaded.prefs.cache_dir = Some(dir.to_string_lossy().into_owned());
        }
        app.apply_settings(loaded);
        app.support_start();
        app.reconcile_cache();
        app.local_songs = app.stored_local_files();
        if let Some(note) = load_note {
            app.server_status = note;
        }
        if app.server.is_none() {
            app.connect_from_saved();
        }
        // Files given on the command line replace the saved queue; otherwise pick up where
        // the last session stopped (paused, not blasting music at start-up).
        let given_files = app.queue.len();
        let mut resume = None;
        if given_files == 0 {
            if let Some(snap) = app.storage.as_ref().and_then(|s| s.queue().load().ok().flatten()) {
                app.queue = Queue::from_snapshot(&snap);
                app.queue.repoint(moved::repointed);
                app.give_local_ids();
                resume = Some(snap.position_ms);
            }
        }
        app.queue_saved = app.queue.fingerprint();
        // (Before anything is queued ahead: Repeat One would put the same song there.)
        if app.prefs.repeat_one_after == 1 && app.queue.repeat == Repeat::One {
            app.queue.repeat = Repeat::Off;
        }
        clean_leftovers(&app.cache_dir, &app.updates_dir());
        if app.queue.len() > 0 || app.server.is_some() {
            app.ensure_player();
            if given_files > 0 {
                app.play_entry(0);
            } else if let Some(pos) = resume {
                app.restore_playback(pos);
            }
        }
        app.drop_unplayed(false);
        // Which songs of the kept albums are already on disk.
        app.sync_kept();
        app.offline_ready = app
            .offline
            .iter()
            .flat_map(|a| a.songs.iter())
            .filter(|(id, suffix)| download::cache_path(&app.cache_dir, id, suffix.as_deref()).exists())
            .map(|(id, _)| id.clone())
            .collect();
        app.start_server_session();
        if app.server.is_none() {
            app.load_library();
        }
        // Debug builds: VIZAMBA_DEBUG_LINK=<address> opens the link warning; VIZAMBA_DEBUG_UPDATE=checking|available|downloading|ready|failed
        // (with ,settings) shows that state of the update, a download advancing by itself, for screenshots.
        #[cfg(debug_assertions)]
        {
            if let Ok(url) = std::env::var("VIZAMBA_DEBUG_LINK") {
                app.dialog = Some(Dialog::ExternalLink(url));
            }
            if let Ok(v) = std::env::var("VIZAMBA_DEBUG_UPDATE") {
                let release = update::Release { version: "9.9.9".into(), notes: String::new(), file_name: "Vizamba.AppImage".into(), file_url: String::new(), signature_url: String::new() };
                for word in v.split(',') {
                    match word {
                        "checking" => app.update = UpdateState::Checking,
                        "available" => app.update = UpdateState::Available(release.clone()),
                        "ready" => app.update = UpdateState::Ready(release.clone(), std::path::PathBuf::new()),
                        "failed" => app.update = UpdateState::Failed("no network".into()),
                        "downloading" => {
                            let progress = std::sync::Arc::new(update::Progress::new());
                            let feed = progress.clone();
                            std::thread::spawn(move || {
                                let mut done = 0u64;
                                loop {
                                    done = (done + 600_000).min(29_000_000);
                                    feed.advance(done, 29_000_000);
                                    std::thread::sleep(std::time::Duration::from_millis(250));
                                }
                            });
                            app.update = UpdateState::Downloading(release.clone(), false, progress);
                        }
                        "settings" => app.open_settings(SettingsCategory::Updates, None),
                        _ => {}
                    }
                }
            }
        }
        // Debug builds: VIZAMBA_DEBUG_DOCK=equalizer|lyrics|visualizer|queue|party opens the shortcut's popup (options: add ,options) for screenshots.
        #[cfg(debug_assertions)]
        if let Ok(v) = std::env::var("VIZAMBA_DEBUG_DOCK") {
            for word in v.split(',') {
                match word {
                    "equalizer" => app.dock_item = Item::Equalizer,
                    "lyrics" => app.dock_item = Item::Lyrics,
                    "visualizer" => app.dock_item = Item::Visualizer,
                    "queue" => app.dock_item = Item::Queue,
                    "party" => app.dock_item = Item::Chat,
                    "options" => app.dock_options = true,
                    "top" => (app.dock_fx, app.dock_fy) = (0.0, 1.0),
                    "topleft" => (app.dock_fx, app.dock_fy) = (1.0, 1.0),
                    "bottomleft" => (app.dock_fx, app.dock_fy) = (1.0, 0.0),
                    "middle" => (app.dock_fx, app.dock_fy) = (0.5, 0.3),
                    _ => {}
                }
            }
            app.dock_open = !v.split(',').all(|w| matches!(w, "options" | "top" | "topleft" | "bottomleft" | "middle"));
            app.dock_visible = true;
            app.dock_open_ms = 0;
        }
        {
            let tx = app.jobs.clone();
            match media::Media::new(move |e| {
                let _ = tx.send(Message::Media(e));
            }) {
                Ok(m) => {
                    app.media = Some(m);
                    app.media_status = "working".to_string();
                }
                Err(e) => app.media_status = i18n::trf("not available. {}", &[(e).to_string()]),
            }
        }
        {
            let tx = app.jobs.clone();
            match krunner::Runner::start(app.krunner_shared.clone(), move |c| {
                let _ = tx.send(Message::KRunner(c));
            }) {
                Ok(r) => {
                    app.krunner = Some(r);
                    app.krunner_status = "working".to_string();
                }
                Err(e) => app.krunner_status = i18n::trf("not available. {}", &[e]),
            }
        }
        {
            let tx = app.jobs.clone();
            app.tray = tray::Tray::spawn(move |e| {
                let _ = tx.send(Message::Tray(e));
            });
        }
        let first_scale = app.scale();
        app.scale_read.set(first_scale);
        app.window = app.drawn(first_scale);
        let (window_id, open_window) = iced::window::open(window_settings(app.window, app.custom_title));
        app.window_id = Some(window_id);
        let size = open_window.then(|id| Task::batch([iced::window::size(id).map(Message::Resized), iced::window::scale_factor(id).map(Message::ScreenScale), window_handle(id)]));
        // Analyse each file's loudness off the UI thread.
        let analyses = app.queue.entries().iter().filter(|t| t.path.exists() && app.queue.meta(t.id).is_none()).map(|t| {
            let (id, path) = (t.id, t.path.clone());
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                vizamba_audio::lower_priority();
                let params = vizamba_audio::track::TrackParams { enabled: false, ..Default::default() };
                let _ = tx.send(vizamba_audio::analyze_with(&path, params).ok());
            });
            Task::perform(rx, move |r| match r.ok().flatten() {
                Some(a) => { let edges = a.complete.then(|| smart::edges(&a.levels)); Message::Analysed(id, a.levels, a.lufs, a.peak, Some((a.vocals, a.vocals_tuned || !a.complete)), None, false, edges) },
                None => Message::Analysed(id, Vec::new(), None, 0.0, None, None, false, None),
            })
        }).collect::<Vec<_>>();
        app.lyric_p = app.lyric_target();
        app.load_playlist_images();
        (app, Task::batch(std::iter::once(size).chain(analyses)))
    }
}
