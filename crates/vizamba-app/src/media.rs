//! Talking to the desktop's media system: the keyboard's media keys, and on Linux the
//! MPRIS interface, which KDE's media widget, `playerctl` and similar tools use to show
//! what is playing and to control it.

use std::time::Duration;

use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig, SeekDirection};

/// What the desktop asked for, in the app's own terms.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    TogglePause,
    Next,
    Previous,
    /// Jump by this many seconds (negative = back).
    SeekBy(f64),
    /// Jump to this many seconds into the track.
    SeekTo(f64),
    /// 0.0 to 1.0.
    SetVolume(f32),
}

/// Translate a desktop event. `playing` matters because "Play" while playing, or
/// "Pause" while paused, must do nothing instead of toggling. `seek_step` is the jump for
/// a seek request without an amount.
pub fn command_for(event: &MediaControlEvent, playing: bool, seek_step: f64) -> Option<Command> {
    let sign = |d: &SeekDirection| if matches!(d, SeekDirection::Forward) { 1.0 } else { -1.0 };
    match event {
        MediaControlEvent::Play => (!playing).then_some(Command::TogglePause),
        MediaControlEvent::Pause | MediaControlEvent::Stop => playing.then_some(Command::TogglePause),
        MediaControlEvent::Toggle => Some(Command::TogglePause),
        MediaControlEvent::Next => Some(Command::Next),
        MediaControlEvent::Previous => Some(Command::Previous),
        MediaControlEvent::Seek(d) => Some(Command::SeekBy(sign(d) * seek_step)),
        MediaControlEvent::SeekBy(d, by) => Some(Command::SeekBy(sign(d) * by.as_secs_f64())),
        MediaControlEvent::SetPosition(MediaPosition(p)) => Some(Command::SeekTo(p.as_secs_f64())),
        // The number comes over D-Bus, which can carry "not a number": stored, it would make the settings file unreadable.
        MediaControlEvent::SetVolume(v) if v.is_finite() => Some(Command::SetVolume(v.clamp(0.0, 1.0) as f32)),
        _ => None,
    }
}

#[cfg(not(windows))]
pub struct Media {
    controls: MediaControls,
}

#[cfg(not(windows))]
impl Media {
    pub fn new(on_event: impl Fn(MediaControlEvent) + Send + 'static) -> Result<Self, String> {
        if !cfg!(target_os = "linux") {
            return Err(crate::i18n::tr("not available on this system").to_string());
        }
        let mut controls = MediaControls::new(PlatformConfig { dbus_name: "vizamba", display_name: "Vizamba", hwnd: None }).map_err(|e| e.to_string())?;
        controls.attach(on_event).map_err(|e| e.to_string())?;
        Ok(Self { controls })
    }

    pub fn set_track(&mut self, title: &str, artist: Option<&str>, album: Option<&str>, cover_url: Option<&str>, duration: Option<Duration>) {
        let _ = self.controls.set_metadata(MediaMetadata { title: Some(title), artist, album, cover_url, duration });
    }

    pub fn set_state(&mut self, playing: Option<bool>, position: Duration) {
        let progress = Some(MediaPosition(position));
        let _ = self.controls.set_playback(match playing {
            Some(true) => MediaPlayback::Playing { progress },
            Some(false) => MediaPlayback::Paused { progress },
            None => MediaPlayback::Stopped,
        });
    }

    pub fn set_volume(&mut self, volume: f64) {
        #[cfg(target_os = "linux")]
        let _ = self.controls.set_volume(volume);
        #[cfg(not(target_os = "linux"))]
        let _ = volume;
    }
}

#[cfg(windows)]
enum Cmd {
    Track { title: String, artist: Option<String>, album: Option<String>, cover: Option<String>, duration: Option<Duration> },
    State(Option<bool>, Duration),
}

#[cfg(windows)]
pub struct Media {
    tx: std::sync::mpsc::Sender<Cmd>,
}

#[cfg(windows)]
unsafe fn helper_window() -> Option<*mut std::ffi::c_void> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, WS_EX_TOOLWINDOW, WS_POPUP};
    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
    let title: Vec<u16> = "Vizamba media controls\0".encode_utf16().collect();
    let hwnd = CreateWindowExW(
        WS_EX_TOOLWINDOW,
        class.as_ptr(),
        title.as_ptr(),
        WS_POPUP,
        0,
        0,
        0,
        0,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        std::ptr::null(),
    );
    (!hwnd.is_null()).then_some(hwnd)
}

#[cfg(windows)]
impl Media {
    pub fn new(on_event: impl Fn(MediaControlEvent) + Send + 'static) -> Result<Self, String> {
        use std::sync::mpsc::{channel, RecvTimeoutError};
        use windows_sys::Win32::UI::WindowsAndMessaging::{DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE};
        let (tx, rx) = channel::<Cmd>();
        let (ready_tx, ready_rx) = channel::<Result<(), String>>();
        std::thread::Builder::new()
            .name("vizamba-media".into())
            .spawn(move || {
                let Some(hwnd) = (unsafe { helper_window() }) else {
                    let _ = ready_tx.send(Err(crate::i18n::tr("could not create the helper window").to_string()));
                    return;
                };
                let mut controls = match MediaControls::new(PlatformConfig { dbus_name: "vizamba", display_name: "Vizamba", hwnd: Some(hwnd) }) {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = ready_tx.send(Err(crate::i18n::trf("Windows refused the media session ({})", &[e.to_string()])));
                        return;
                    }
                };
                if let Err(e) = controls.attach(on_event) {
                    let _ = ready_tx.send(Err(crate::i18n::trf("could not enable the buttons ({})", &[e.to_string()])));
                    return;
                }
                let _ = ready_tx.send(Ok(()));
                let mut msg: MSG = unsafe { std::mem::zeroed() };
                loop {
                    unsafe {
                        while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                            TranslateMessage(&msg);
                            DispatchMessageW(&msg);
                        }
                    }
                    match rx.recv_timeout(Duration::from_millis(30)) {
                        Ok(Cmd::Track { title, artist, album, cover, duration }) => {
                            let _ = controls.set_metadata(MediaMetadata { title: Some(&title), artist: artist.as_deref(), album: album.as_deref(), cover_url: None, duration });
                            if cover.is_some() {
                                let _ = controls.set_metadata(MediaMetadata { title: Some(&title), artist: artist.as_deref(), album: album.as_deref(), cover_url: cover.as_deref(), duration });
                            }
                        }
                        Ok(Cmd::State(playing, position)) => {
                            let progress = Some(MediaPosition(position));
                            let _ = controls.set_playback(match playing {
                                Some(true) => MediaPlayback::Playing { progress },
                                Some(false) => MediaPlayback::Paused { progress },
                                None => MediaPlayback::Stopped,
                            });
                        }
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        ready_rx.recv_timeout(Duration::from_secs(2)).map_err(|_| crate::i18n::tr("no answer from the media thread").to_string())??;
        Ok(Self { tx })
    }

    pub fn set_track(&mut self, title: &str, artist: Option<&str>, album: Option<&str>, cover_url: Option<&str>, duration: Option<Duration>) {
        let _ = self.tx.send(Cmd::Track {
            title: title.to_string(),
            artist: artist.map(str::to_string),
            album: album.map(str::to_string),
            cover: cover_url.map(str::to_string),
            duration,
        });
    }

    pub fn set_state(&mut self, playing: Option<bool>, position: Duration) {
        let _ = self.tx.send(Cmd::State(playing, position));
    }

    pub fn set_volume(&mut self, volume: f64) {
        let _ = volume;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn play_and_pause_do_not_toggle_when_already_in_that_state() {
        assert_eq!(command_for(&MediaControlEvent::Play, false, 5.0), Some(Command::TogglePause));
        assert_eq!(command_for(&MediaControlEvent::Play, true, 5.0), None);
        assert_eq!(command_for(&MediaControlEvent::Pause, true, 5.0), Some(Command::TogglePause));
        assert_eq!(command_for(&MediaControlEvent::Pause, false, 5.0), None);
        assert_eq!(command_for(&MediaControlEvent::Toggle, false, 5.0), Some(Command::TogglePause));
        assert_eq!(command_for(&MediaControlEvent::Next, true, 5.0), Some(Command::Next));
    }

    #[test]
    fn seeking_and_volume_are_translated() {
        let step = 5.0;
        assert_eq!(command_for(&MediaControlEvent::Seek(SeekDirection::Backward), true, step), Some(Command::SeekBy(-5.0)));
        assert_eq!(
            command_for(&MediaControlEvent::SeekBy(SeekDirection::Forward, Duration::from_secs(30)), true, step),
            Some(Command::SeekBy(30.0))
        );
        assert_eq!(
            command_for(&MediaControlEvent::SetPosition(MediaPosition(Duration::from_secs(90))), true, step),
            Some(Command::SeekTo(90.0))
        );
        assert_eq!(command_for(&MediaControlEvent::SetVolume(1.7), true, step), Some(Command::SetVolume(1.0)));
        assert_eq!(command_for(&MediaControlEvent::SetVolume(f64::NAN), true, step), None);
        assert_eq!(command_for(&MediaControlEvent::Raise, true, step), None);
    }
}
