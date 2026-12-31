//! Messages about the window, the desktop, and the full screen and small lyrics views.

use super::*;

impl App {
    pub(super) fn on_window(&mut self, msg: Message) {
        match msg {
            Message::ToggleCloseToTray => self.close_to_tray = !self.close_to_tray,
            Message::TitleDrag => {
                if let Some(id) = self.window_id {
                    self.tasks.push(iced::window::drag(id));
                }
            }
            Message::ToggleOnTop => {
                if !can_stay_on_top() {
                    self.notify(i18n::tr("Wayland does not let a program keep its own window on top. Use your desktop's own \"keep above\" (for example the window's right-click menu)."));
                    return;
                }
                self.on_top = !self.on_top;
                self.apply_on_top();
            }
            Message::KeepAboveDone(on, ok) => {
                if !ok && self.on_top == on {
                    self.on_top = !on;
                    self.notify(i18n::tr("The desktop did not keep the window above the others."));
                }
            }
            Message::TitlePress => self.title_pressed = true,
            Message::TitleRelease => self.title_pressed = false,
            Message::TitleMove => {
                // The window follows the pointer from the first movement with the button down, not
                // from the press: a press that starts a drag at once swallows a double click.
                if std::mem::take(&mut self.title_pressed) {
                    self.update_inner(Message::TitleDrag);
                }
            }
            Message::TitleMinimize => {
                if let Some(id) = self.window_id {
                    self.tasks.push(iced::window::minimize(id, true));
                }
            }
            Message::TitleMaximize => {
                if let Some(id) = self.window_id {
                    self.tasks.push(iced::window::toggle_maximize(id));
                    self.tasks.push(iced::window::is_maximized(id).map(Message::Maximized));
                }
            }
            Message::Maximized(on) => self.maximized = on,
            Message::ResizeEdge(direction) => {
                if let Some(id) = self.window_id {
                    self.tasks.push(iced::window::drag_resize(id, direction));
                }
            }
            Message::ToggleCustomTitle => {
                self.custom_title = !self.custom_title;
                if let Some(id) = self.window_id {
                    self.tasks.push(iced::window::toggle_decorations(id));
                    if let Some(mini) = self.mini_window {
                        self.tasks.push(iced::window::toggle_decorations(mini));
                    }
                    // The drawn area gains or loses the title bar's height.
                    self.window = self.drawn(self.scale());
                    self.tasks.push(iced::window::size(id).map(Message::Resized));
                }
            }
            Message::DesktopSynced(wanted, result) => match result {
                Ok(true) if wanted => self.notify(i18n::tr("Added Vizamba to your application menu. You can turn this off under Settings > Window.")),
                Ok(true) => self.notify(i18n::tr("Removed Vizamba from your application menu.")),
                Ok(false) => {}
                Err(e) => {
                    if wanted {
                        self.desktop_entry = false;
                    }
                    self.notify_error(i18n::trf("Could not change the application menu entry: {}", &[(e).to_string()]), &e);
                }
            },
            Message::ToggleDesktopEntry => {
                self.desktop_entry = !self.desktop_entry;
                self.sync_desktop();
            }
            Message::TogglePet => self.pet = !self.pet,
            Message::Pet(choice) => {
                if let Some(task) = self.choose_pet(choice) {
                    self.tasks.push(task);
                }
            }
            Message::PetOwnPicked(path) => {
                if let Some(path) = path {
                    self.tasks.push(Task::perform(
                        async move { tokio::task::spawn_blocking(move || vizamba_core::safefile::read_image(&path)).await.unwrap_or(Err(vizamba_core::safefile::Refused::Unreadable)) },
                        Message::PetOwnRead,
                    ));
                }
            }
            Message::PetOwnRead(read) => self.own_pet_read(read),
            Message::ScreenScale(scale) => self.screen_scale = scale.max(0.1),
            Message::Tray(event) => match event {
                tray::TrayEvent::ToggleWindow => self.toggle_window(),
                tray::TrayEvent::TogglePause => self.update_inner(Message::TogglePause),
                tray::TrayEvent::Next => self.update_inner(Message::Next),
                tray::TrayEvent::Previous => self.update_inner(Message::Previous),
                tray::TrayEvent::Quit => self.quit(),
            },
            Message::CloseRequested => {
                // Only go to the tray when there is a tray to come back from.
                let to_tray = self.close_to_tray && self.tray.as_ref().is_some_and(|t| t.is_online());
                match close_step(to_tray, self.tray_hint_seen, self.dialog.is_some()) {
                    CloseStep::Quit => self.quit(),
                    CloseStep::Explain if self.window_id.is_some() => {
                        self.tray_hint_seen = true;
                        self.dialog = Some(Dialog::TrayHint);
                    }
                    CloseStep::Explain | CloseStep::Hide => self.hide_to_tray(),
                }
            }
            Message::TrayHintClose => {
                if matches!(self.dialog, Some(Dialog::TrayHint)) {
                    self.hide_to_tray();
                }
            }
            Message::WindowHandle(hwnd) => {
                let tx = self.jobs.clone();
                thumbbar::install(hwnd, move |button| {
                    let _ = tx.send(Message::ThumbButton(button));
                });
                self.thumb_sent = thumbbar::State::default();
                self.sync_thumbbar();
            }
            _ => debug_assert!(false, "routed to the wrong place"),
        }
    }

    pub(super) fn on_full_screen(&mut self, msg: Message) {
        match msg {
            Message::ToggleFullViz => {
                self.full_viz = !self.full_viz;
                // The lyrics' options belong to the lyrics.
                self.lyric_menu = None;
            }
            Message::ToggleFullQueue => {
                // The queue beside the full-screen lyrics (it opens on the right unless it was moved).
                self.lyric_full_queue = !self.lyric_full_queue;
                self.fq_detached = false;
                self.fq_scroll = 0.0;
                self.fq_cmd = 0.0;
                self.follow_full_queue(true);
            }
            Message::MoveFullQueue => {
                // The queue keeps its place in the widget tree while it moves, so its scroll position stays as it was.
                self.lyric_queue_left = !self.lyric_queue_left;
                self.fq_swap = self.animations.then_some(0.0);
            }
            Message::PlayQueueAt(i) => {
                if let Some(id) = self.queue.id_at(i) {
                    self.play_entry(id);
                }
            }
            Message::MiniResized(size) => {
                self.mini_size = size;
                // The size is remembered for the form it is in (with lyrics, or the short one).
                let content_h = (size.height - self.mini_chrome()).max(0.0);
                if size.width > 0.0 && content_h > 0.0 {
                    let slot = (size.width, content_h);
                    if content_h < size::MINI_COMPACT_H { self.mini_compact = Some(slot) } else { self.mini_full = Some(slot) }
                }
            }
            Message::FullQueueScrolled(y) => {
                if self.fq_anim.is_none() && (y - self.fq_cmd).abs() > 2.0 {
                    self.fq_detached = true;
                }
                self.fq_scroll = y;
            }
            Message::FullQueuePress(i) => {
                if let Some(r) = self.fq_rect() {
                    if self.cursor.x >= r.x + r.width - size::SCROLL_HIT && self.cursor.x <= r.x + r.width {
                        return;
                    }
                }
                self.fq_press = Some((i, self.cursor));
            }
            Message::FullQueueSync => {
                self.fq_detached = false;
                self.follow_full_queue(false);
            }
            Message::ToggleMiniLyrics => match self.mini_window.take() {
                Some(id) => {
                    set_mini_window(None);
                    self.tasks.push(iced::window::close(id));
                }
                None => {
                    let scale = self.zoom;
                    let bar = self.mini_chrome();
                    // With the lyrics open it opens with lyrics; with them closed it opens short,
                    // without. Either way at the size it last had in that form.
                    let (open_w, open_h) = if self.lyrics_open() {
                        self.mini_full.unwrap_or((size::MINI_LYRICS_W, size::MINI_LYRICS_H))
                    } else {
                        self.mini_compact.unwrap_or((size::MINI_LYRICS_W, size::MINI_SHORT_H))
                    };
                    let (id, open) = iced::window::open(iced::window::Settings {
                        size: Size::new(open_w * scale, (open_h + bar) * scale),
                        min_size: Some(Size::new(size::MINI_LYRICS_MIN_W * scale, (size::MINI_LYRICS_MIN_H + bar) * scale)),
                        decorations: !self.custom_title,
                        #[cfg(target_os = "linux")]
                        platform_specific: iced::window::settings::PlatformSpecific { application_id: "vizamba".to_string(), ..Default::default() },
                        level: iced::window::Level::AlwaysOnTop,
                        icon: brand::window_icon(),
                        exit_on_close_request: false,
                        ..Default::default()
                    });
                    self.mini_window = Some(id);
                    self.mini_size = Size::new(open_w, open_h + bar);
                    set_mini_window(Some(id));
                    // Wayland ignores the window level, so on KDE the window manager is asked.
                    if on_wayland() && keep_above::available() {
                        self.spawn(async {
                            let _ = tokio::task::spawn_blocking(|| keep_above::set(true, keep_above::Scope::Mini)).await;
                            Message::Noop
                        });
                    }
                    self.tasks.push(open.map(|_| Message::Noop));
                    if let Some(current) = self.queue.current() {
                        self.request_lyrics(current);
                    }
                }
            },
            Message::MiniDrag => {
                if let Some(id) = self.mini_window {
                    self.tasks.push(iced::window::drag(id));
                }
            }
            Message::MiniMinimize => {
                if let Some(id) = self.mini_window {
                    self.tasks.push(iced::window::minimize(id, true));
                }
            }
            Message::MiniEdge(direction) => {
                if let Some(id) = self.mini_window {
                    self.tasks.push(iced::window::drag_resize(id, direction));
                }
            }
            Message::MiniClosed => {
                if let Some(id) = self.mini_window.take() {
                    set_mini_window(None);
                    self.tasks.push(iced::window::close(id));
                }
            }
            Message::ZoomIn => self.set_zoom(self.zoom + ui::theme::zoom::STEP),
            Message::ZoomOut => self.set_zoom(self.zoom - ui::theme::zoom::STEP),
            Message::ZoomReset => self.set_zoom(ui::theme::zoom::DEFAULT),
            Message::ToggleIncludeLocal => {
                // The switch answers the question, if it is still open.
                self.choice.take_if(|c| matches!(c, Choice::IncludeLocal));
                self.set_local_included(!self.includes_local());
            }
            Message::ToggleLocalLabel => self.local_label = !self.local_label,
            Message::ToggleAutoScale => {
                let old = self.scale();
                self.auto_scale = !self.auto_scale;
                self.rescaled(old);
            }
            _ => debug_assert!(false, "routed to the wrong place"),
        }
    }
}
