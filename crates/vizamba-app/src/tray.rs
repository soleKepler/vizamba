//! The system tray icon (Linux: StatusNotifierItem, which KDE shows natively).
//!
//! Left click shows or hides the window; the menu has the basic playback controls and Quit.


/// What the user chose in the tray.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    ToggleWindow,
    TogglePause,
    Next,
    Previous,
    Quit,
}

#[cfg(not(any(target_os = "linux", windows)))]
pub struct Tray;

#[cfg(not(any(target_os = "linux", windows)))]
impl Tray {
    pub fn spawn(_on_event: impl Fn(TrayEvent) + Send + Sync + 'static) -> Option<Self> {
        None
    }
    pub fn is_online(&self) -> bool {
        false
    }
    pub fn set(&self, _playing: bool, _song: &str) {}
}

#[cfg(target_os = "linux")]
pub use linux::Tray;

#[cfg(windows)]
pub use windows::Tray;

#[cfg(windows)]
mod windows {
    use super::TrayEvent;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    use std::sync::Arc;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    use windows_sys::Win32::UI::WindowsAndMessaging::{DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE};

    const CHECK_EVERY: Duration = Duration::from_secs(3);
    const GONE: &str = "Windows does not show it";
    const MAX_REBUILDS: u32 = 5;
    const ICON_PNG: &[u8] = include_bytes!("../../../packaging/vizamba.png");

    enum Command {
        Set(bool, String),
    }

    pub struct Tray {
        commands: mpsc::Sender<Command>,
        alive: Arc<AtomicBool>,
        note: Arc<Mutex<String>>,
    }

    fn icon() -> Option<Icon> {
        let image = image::load_from_memory(ICON_PNG).ok()?.resize(32, 32, image::imageops::FilterType::Lanczos3).to_rgba8();
        let (width, height) = image.dimensions();
        Icon::from_rgba(image.into_raw(), width, height).ok()
    }

    impl Tray {
        pub fn spawn(on_event: impl Fn(TrayEvent) + Send + Sync + 'static) -> Option<Self> {
            let on_event = Arc::new(on_event);
            let alive = Arc::new(AtomicBool::new(false));
            let (commands, inbox) = mpsc::channel::<Command>();
            let (ready_tx, ready_rx) = mpsc::channel::<bool>();
            let flag = alive.clone();
            let note = Arc::new(Mutex::new("starting".to_string()));
            let thread_note = note.clone();
            std::thread::spawn(move || {
                let note = thread_note;
                let toggle = MenuItem::with_id("toggle", crate::i18n::tr("Show / hide Vizamba"), true, None);
                let pause = MenuItem::with_id("pause", crate::i18n::tr("Play"), true, None);
                let next = MenuItem::with_id("next", crate::i18n::tr("Next"), true, None);
                let previous = MenuItem::with_id("previous", crate::i18n::tr("Previous"), true, None);
                let quit = MenuItem::with_id("quit", crate::i18n::tr("Quit"), true, None);
                let menu = Menu::new();
                let built = menu
                    .append_items(&[&toggle, &PredefinedMenuItem::separator(), &previous, &pause, &next, &PredefinedMenuItem::separator(), &quit])
                    .is_ok();
                let Some(icon) = icon().filter(|_| built) else {
                    *note.lock().unwrap() = "could not be set up".to_string();
                    let _ = ready_tx.send(false);
                    return;
                };
                let for_menu = on_event.clone();
                MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
                    let chosen = match event.id.0.as_str() {
                        "toggle" => Some(TrayEvent::ToggleWindow),
                        "pause" => Some(TrayEvent::TogglePause),
                        "next" => Some(TrayEvent::Next),
                        "previous" => Some(TrayEvent::Previous),
                        "quit" => Some(TrayEvent::Quit),
                        _ => None,
                    };
                    if let Some(chosen) = chosen {
                        for_menu(chosen);
                    }
                }));
                let for_click = on_event.clone();
                TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                        for_click(TrayEvent::ToggleWindow);
                    }
                }));
                let build = || TrayIconBuilder::new().with_menu(Box::new(menu.clone())).with_menu_on_left_click(false).with_tooltip("Vizamba").with_icon(icon.clone()).build();
                let mut tray = match build() {
                    Ok(t) => Some(t),
                    Err(e) => {
                        *note.lock().unwrap() = format!("could not be created. {e}");
                        let _ = ready_tx.send(false);
                        return;
                    }
                };
                *note.lock().unwrap() = "working".to_string();
                flag.store(true, Ordering::Relaxed);
                let _ = ready_tx.send(true);
                let mut tip = "Vizamba".to_string();
                let mut checked = Instant::now();
                let mut rebuilds = 0u32;
                loop {
                    unsafe {
                        let mut message: MSG = std::mem::zeroed();
                        while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                            TranslateMessage(&message);
                            DispatchMessageW(&message);
                        }
                    }
                    if checked.elapsed() >= CHECK_EVERY {
                        checked = Instant::now();
                        let placed = tray.as_ref().is_some_and(|t| t.rect().is_some());
                        if !placed && rebuilds < MAX_REBUILDS {
                            rebuilds += 1;
                            drop(tray.take());
                            tray = build().ok();
                            if let Some(t) = &tray {
                                let _ = t.set_tooltip(Some(tip.clone()));
                            }
                            *note.lock().unwrap() = format!("was not shown by Windows, made again ({rebuilds})");
                        } else if placed && rebuilds > 0 {
                            *note.lock().unwrap() = "working".to_string();
                        } else if !placed {
                            *note.lock().unwrap() = GONE.to_string();
                        }
                    }
                    match inbox.recv_timeout(Duration::from_millis(30)) {
                        Ok(Command::Set(playing, song)) => {
                            pause.set_text(if playing { crate::i18n::tr("Pause") } else { crate::i18n::tr("Play") });
                            tip = if song.is_empty() { "Vizamba".to_string() } else { format!("Vizamba: {song}") };
                            if let Some(t) = &tray {
                                let _ = t.set_tooltip(Some(tip.clone()));
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
                flag.store(false, Ordering::Relaxed);
            });
            match ready_rx.recv_timeout(Duration::from_secs(3)) {
                Ok(true) => Some(Tray { commands, alive, note }),
                _ => None,
            }
        }

        pub fn is_online(&self) -> bool {
            self.alive.load(Ordering::Relaxed) && self.status() != GONE
        }

        pub fn status(&self) -> String {
            self.note.lock().map(|n| n.clone()).unwrap_or_default()
        }

        pub fn set(&self, playing: bool, song: &str) {
            let _ = self.commands.send(Command::Set(playing, song.to_string()));
        }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::TrayEvent;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    use ksni::blocking::{Handle, TrayMethods};
    use ksni::menu::{MenuItem, StandardItem};

    type Callback = Arc<dyn Fn(TrayEvent) + Send + Sync>;

    struct SgTray {
        on_event: Callback,
        playing: bool,
        /// What is playing, shown as the tooltip.
        song: String,
        /// Whether the desktop's tray (StatusNotifierWatcher) is there to show the icon.
        online: Arc<AtomicBool>,
    }

    pub(super) fn icon() -> ksni::Icon {
        const N: u32 = 64;
        let rgba = crate::brand::icon(N);
        let mut data = Vec::with_capacity(rgba.len());
        for p in rgba.chunks(4) {
            data.extend_from_slice(&[p[3], p[0], p[1], p[2]]);
        }
        ksni::Icon { width: N as i32, height: N as i32, data }
    }

    impl ksni::Tray for SgTray {
        fn id(&self) -> String {
            "vizamba".into()
        }

        fn title(&self) -> String {
            if self.song.is_empty() { "Vizamba".into() } else { format!("Vizamba: {}", self.song) }
        }

        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            vec![icon()]
        }

        /// What the desktop shows when the pointer rests on the icon.
        fn tool_tip(&self) -> ksni::ToolTip {
            ksni::ToolTip {
                title: "Vizamba".into(),
                description: if self.song.is_empty() { crate::i18n::tr("Nothing playing").into() } else { self.song.clone() },
                ..Default::default()
            }
        }

        fn watcher_online(&self) {
            self.online.store(true, Ordering::Relaxed);
        }

        fn watcher_offline(&self, _reason: ksni::OfflineReason) -> bool {
            self.online.store(false, Ordering::Relaxed);
            true // keep running: the tray may come back
        }

        /// Left click.
        fn activate(&mut self, _x: i32, _y: i32) {
            (self.on_event)(TrayEvent::ToggleWindow);
        }

        fn menu(&self) -> Vec<MenuItem<Self>> {
            let item = |label: &str, event: TrayEvent| {
                StandardItem {
                    label: label.into(),
                    activate: Box::new(move |t: &mut Self| (t.on_event)(event)),
                    ..Default::default()
                }
                .into()
            };
            vec![
                item(crate::i18n::tr("Show / hide Vizamba"), TrayEvent::ToggleWindow),
                MenuItem::Separator,
                item(crate::i18n::tr("Previous"), TrayEvent::Previous),
                item(if self.playing { crate::i18n::tr("Pause") } else { crate::i18n::tr("Play") }, TrayEvent::TogglePause),
                item(crate::i18n::tr("Next"), TrayEvent::Next),
                MenuItem::Separator,
                item(crate::i18n::tr("Quit"), TrayEvent::Quit),
            ]
        }
    }

    pub struct Tray {
        handle: Handle<SgTray>,
        online: Arc<AtomicBool>,
    }

    impl Tray {
        /// Show the icon. `on_event` is called from another thread. `None` if the desktop has
        /// no tray to show it in (or the platform is not supported yet).
        pub fn spawn(on_event: impl Fn(TrayEvent) + Send + Sync + 'static) -> Option<Self> {
            if !cfg!(target_os = "linux") {
                return None; // Windows tray comes later
            }
            let online = Arc::new(AtomicBool::new(true));
            let tray = SgTray { on_event: Arc::new(on_event), playing: false, song: String::new(), online: online.clone() };
            tray.spawn().ok().map(|handle| Tray { handle, online })
        }

        /// Is there a tray to show the icon? Without one, hiding the window would strand the user.
        pub fn is_online(&self) -> bool {
            self.online.load(Ordering::Relaxed)
        }

        /// Keep the menu label and the tooltip in step with the player.
        pub fn set(&self, playing: bool, song: &str) {
            let song = song.to_string();
            self.handle.update(move |t: &mut SgTray| {
                t.playing = playing;
                t.song = song;
            });
        }
    }

}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    #[test]
    fn the_icon_is_a_well_formed_argb_image() {
        let i = super::linux::icon();
        assert_eq!(i.data.len(), (i.width * i.height * 4) as usize);
        // Corners are transparent, the middle is opaque.
        assert_eq!(i.data[0], 0);
        let mid = ((40 * i.width + 12) * 4) as usize;
        assert_eq!(i.data[mid], 255);
    }
}
