#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Previous,
    PlayPause,
    Next,
    Favourite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct State {
    pub has_song: bool,
    /// A song follows the one that plays.
    pub has_next: bool,
    pub playing: bool,
    pub can_favourite: bool,
    pub favourite: bool,
}

pub fn button_for(id: u32) -> Option<Button> {
    match id {
        0 => Some(Button::Previous),
        1 => Some(Button::PlayPause),
        2 => Some(Button::Next),
        3 => Some(Button::Favourite),
        _ => None,
    }
}

pub fn tip(button: Button, state: State) -> &'static str {
    match button {
        Button::Previous => crate::i18n::tr("Previous"),
        Button::PlayPause if state.playing => crate::i18n::tr("Pause"),
        Button::PlayPause => crate::i18n::tr("Play"),
        Button::Next => crate::i18n::tr("Next"),
        Button::Favourite if state.favourite => crate::i18n::tr("Remove from favourites"),
        Button::Favourite => crate::i18n::tr("Add to favourites"),
    }
}

pub fn enabled(button: Button, state: State) -> bool {
    match button {
        Button::Favourite => state.has_song && state.can_favourite,
        Button::Next => state.has_song && state.has_next,
        _ => state.has_song,
    }
}

#[cfg(not(windows))]
pub fn install(_hwnd: isize, _on_click: impl Fn(Button) + Send + Sync + 'static) {}

#[cfg(not(windows))]
pub fn update(_state: State) {}

#[cfg(windows)]
pub use windows_impl::{install, update};

#[cfg(windows)]
mod windows_impl {
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};

    use windows::core::w;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{DefSubclassProc, ITaskbarList3, RemoveWindowSubclass, SetWindowSubclass, TaskbarList, THBF_DISABLED, THBF_ENABLED, THB_FLAGS, THB_ICON, THB_TOOLTIP, THUMBBUTTON};
    use windows::Win32::UI::WindowsAndMessaging::{ChangeWindowMessageFilterEx, CreateIcon, PostMessageW, RegisterWindowMessageW, HICON, MSGFLT_ALLOW, WM_APP, WM_COMMAND, WM_NCDESTROY};

    use super::{button_for, enabled, tip, Button, State};
    use crate::thumb_icons::{render, Glyph};

    const SUBCLASS_ID: usize = 0x534f_554e;
    const WM_REFRESH: u32 = WM_APP + 71;
    const THBN_CLICKED: u32 = 0x1800;
    const ICON_SIZE: u32 = 32;

    type Handler = Arc<dyn Fn(Button) + Send + Sync>;

    static HANDLER: Mutex<Option<Handler>> = Mutex::new(None);
    static STATE: Mutex<State> = Mutex::new(State { has_song: false, has_next: false, playing: false, can_favourite: false, favourite: false });
    static WINDOW: Mutex<isize> = Mutex::new(0);
    static ADDED: AtomicBool = AtomicBool::new(false);
    static CREATED: AtomicU32 = AtomicU32::new(0);

    struct Icons {
        previous: HICON,
        play: HICON,
        pause: HICON,
        next: HICON,
        star: HICON,
        star_filled: HICON,
    }

    thread_local! {
        static LIST: RefCell<Option<ITaskbarList3>> = const { RefCell::new(None) };
        static ICONS: RefCell<Option<Icons>> = const { RefCell::new(None) };
    }

    fn make_icon(glyph: Glyph) -> HICON {
        let rgba = render(glyph, ICON_SIZE);
        let mut and_mask = Vec::with_capacity(rgba.len() / 4);
        let mut bgra = Vec::with_capacity(rgba.len());
        for p in rgba.chunks(4) {
            and_mask.push(p[3].wrapping_sub(u8::MAX));
            bgra.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
        }
        unsafe { CreateIcon(None, ICON_SIZE as i32, ICON_SIZE as i32, 1, 32, and_mask.as_ptr(), bgra.as_ptr()).unwrap_or_default() }
    }

    fn icons() -> Icons {
        Icons {
            previous: make_icon(Glyph::Previous),
            play: make_icon(Glyph::Play),
            pause: make_icon(Glyph::Pause),
            next: make_icon(Glyph::Next),
            star: make_icon(Glyph::Star),
            star_filled: make_icon(Glyph::StarFilled),
        }
    }

    fn buttons(state: State) -> [THUMBBUTTON; 4] {
        ICONS.with(|cell| {
            let mut slot = cell.borrow_mut();
            let set = slot.get_or_insert_with(icons);
            let make = |button: Button, id: u32, icon: HICON| {
                let mut b = THUMBBUTTON { dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS, iId: id, hIcon: icon, ..Default::default() };
                for (i, c) in tip(button, state).encode_utf16().take(259).enumerate() {
                    b.szTip[i] = c;
                }
                b.dwFlags = if enabled(button, state) { THBF_ENABLED } else { THBF_DISABLED };
                b
            };
            // The favourite button is the farthest left; the ids stay what they were.
            [
                make(Button::Favourite, 3, if state.favourite { set.star_filled } else { set.star }),
                make(Button::Previous, 0, set.previous),
                make(Button::PlayPause, 1, if state.playing { set.pause } else { set.play }),
                make(Button::Next, 2, set.next),
            ]
        })
    }

    fn list() -> Option<ITaskbarList3> {
        LIST.with(|cell| {
            let mut slot = cell.borrow_mut();
            if slot.is_none() {
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                    let created: windows::core::Result<ITaskbarList3> = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER);
                    if let Ok(l) = created {
                        if l.HrInit().is_ok() {
                            *slot = Some(l);
                        }
                    }
                }
            }
            slot.clone()
        })
    }

    fn refresh(hwnd: HWND) {
        let state = *STATE.lock().unwrap_or_else(|e| e.into_inner());
        let Some(list) = list() else { return };
        let buttons = buttons(state);
        unsafe {
            if ADDED.load(Ordering::Relaxed) {
                let _ = list.ThumbBarUpdateButtons(hwnd, &buttons);
            } else if list.ThumbBarAddButtons(hwnd, &buttons).is_ok() {
                ADDED.store(true, Ordering::Relaxed);
            }
        }
    }

    unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, _id: usize, _data: usize) -> LRESULT {
        let created = CREATED.load(Ordering::Relaxed);
        if created != 0 && msg == created {
            ADDED.store(false, Ordering::Relaxed);
            refresh(hwnd);
        } else if msg == WM_REFRESH {
            refresh(hwnd);
            return LRESULT(0);
        } else if msg == WM_COMMAND && ((wparam.0 >> 16) & 0xffff) as u32 == THBN_CLICKED {
            if let Some(button) = button_for((wparam.0 & 0xffff) as u32) {
                let handler = HANDLER.lock().unwrap_or_else(|e| e.into_inner()).clone();
                if let Some(handler) = handler {
                    handler(button);
                }
            }
            return LRESULT(0);
        } else if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(proc), SUBCLASS_ID);
            ADDED.store(false, Ordering::Relaxed);
            *WINDOW.lock().unwrap_or_else(|e| e.into_inner()) = 0;
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }

    pub fn install(hwnd: isize, on_click: impl Fn(Button) + Send + Sync + 'static) {
        if hwnd == 0 {
            return;
        }
        *HANDLER.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(on_click));
        *WINDOW.lock().unwrap_or_else(|e| e.into_inner()) = hwnd;
        ADDED.store(false, Ordering::Relaxed);
        let handle = HWND(hwnd as *mut core::ffi::c_void);
        unsafe {
            let message = RegisterWindowMessageW(w!("TaskbarButtonCreated"));
            CREATED.store(message, Ordering::Relaxed);
            let _ = ChangeWindowMessageFilterEx(handle, message, MSGFLT_ALLOW, None);
            let _ = SetWindowSubclass(handle, Some(proc), SUBCLASS_ID, 0);
            let _ = PostMessageW(Some(handle), WM_REFRESH, WPARAM(0), LPARAM(0));
        }
    }

    pub fn update(state: State) {
        *STATE.lock().unwrap_or_else(|e| e.into_inner()) = state;
        let hwnd = *WINDOW.lock().unwrap_or_else(|e| e.into_inner());
        if hwnd != 0 {
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd as *mut core::ffi::c_void)), WM_REFRESH, WPARAM(0), LPARAM(0));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_four_buttons_have_stable_ids_and_honest_tooltips() {
        let _language = crate::i18n::tests::LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        crate::i18n::set(crate::i18n::Language::English);
        let on = State { has_song: true, has_next: true, playing: true, can_favourite: true, favourite: false };
        assert_eq!((0..5).map(button_for).collect::<Vec<_>>(), vec![Some(Button::Previous), Some(Button::PlayPause), Some(Button::Next), Some(Button::Favourite), None]);
        assert_eq!(tip(Button::PlayPause, on), "Pause");
        assert_eq!(tip(Button::PlayPause, State { playing: false, ..on }), "Play");
        assert_eq!(tip(Button::Favourite, on), "Add to favourites");
        assert_eq!(tip(Button::Favourite, State { favourite: true, ..on }), "Remove from favourites");
    }

    #[test]
    fn buttons_are_disabled_without_a_song_and_the_star_needs_a_server_song() {
        let nothing = State::default();
        assert!(!enabled(Button::PlayPause, nothing) && !enabled(Button::Next, nothing) && !enabled(Button::Favourite, nothing));
        let local = State { has_song: true, ..Default::default() };
        assert!(enabled(Button::PlayPause, local) && !enabled(Button::Favourite, local));
        // Next only when a song follows.
        assert!(!enabled(Button::Next, local) && enabled(Button::Next, State { has_next: true, ..local }));
        assert!(enabled(Button::Favourite, State { can_favourite: true, ..local }));
    }
}
