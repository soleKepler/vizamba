use std::time::Instant;

use souvlaki::MediaControlEvent;

use crate::ui::theme::motion;

/// What a count of presses does: a place in the list the settings show, as on the phone.
pub const PLAY_PAUSE: u8 = 0;
pub const NEXT: u8 = 1;
pub const PREVIOUS: u8 = 2;
pub const FAVOURITE: u8 = 3;
pub const REPEAT: u8 = 4;
pub const SHUFFLE: u8 = 5;
pub const NOTHING: u8 = 6;

/// One, two and three presses as a new install has them.
pub const DEFAULT: [u8; 3] = [PLAY_PAUSE, NEXT, PREVIOUS];

/// Whether a media event is a press of the one key. Windows has no toggle: the same key arrives as Play or as Pause,
/// by what the system was told is going on (`split`), so there the system's own Play and Pause buttons count too.
pub fn is_press(event: &MediaControlEvent, split: bool) -> bool {
    matches!(event, MediaControlEvent::Toggle) || (split && matches!(event, MediaControlEvent::Play | MediaControlEvent::Pause))
}

/// The presses of the run that is still open.
#[derive(Debug, Default)]
pub struct Counter {
    count: u8,
    last: Option<Instant>,
}

impl Counter {
    /// A press at `now`. The count comes back at once when no further press could change what happens.
    pub fn press(&mut self, now: Instant, chosen: [u8; 3]) -> Option<u8> {
        self.count += 1;
        self.last = Some(now);
        if chosen.iter().skip(self.count as usize).all(|a| *a == NOTHING) {
            return self.take();
        }
        None
    }

    /// The count of a run that no press has followed for long enough.
    pub fn due(&mut self, now: Instant) -> Option<u8> {
        if self.last.is_some_and(|last| now.duration_since(last) >= motion::PRESS_GAP) {
            return self.take();
        }
        None
    }

    fn take(&mut self) -> Option<u8> {
        self.last = None;
        Some(std::mem::take(&mut self.count)).filter(|n| *n > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(start: Instant, ms: u64) -> Instant {
        start + std::time::Duration::from_millis(ms)
    }

    #[test]
    fn a_run_is_counted_and_waits_for_the_next_press() {
        let (t, mut c) = (Instant::now(), Counter::default());
        assert_eq!(c.press(t, DEFAULT), None);
        assert_eq!(c.due(after(t, 100)), None);
        assert_eq!(c.due(after(t, 400)), Some(1));
        assert_eq!(c.due(after(t, 900)), None, "a run is handed out once");
        assert_eq!(c.press(after(t, 1000), DEFAULT), None);
        assert_eq!(c.press(after(t, 1200), DEFAULT), None);
        assert_eq!(c.due(after(t, 1500)), None, "the wait starts again with each press");
        assert_eq!(c.due(after(t, 1600)), Some(2));
    }

    #[test]
    fn a_press_is_a_toggle_and_on_windows_also_a_play_or_a_pause() {
        use MediaControlEvent as E;
        for split in [false, true] {
            assert!(is_press(&E::Toggle, split));
            assert!(!is_press(&E::Next, split));
            assert!(!is_press(&E::Stop, split));
        }
        assert!(!is_press(&E::Play, false));
        assert!(!is_press(&E::Pause, false));
        assert!(is_press(&E::Play, true));
        assert!(is_press(&E::Pause, true));
    }

    #[test]
    fn three_presses_act_at_once() {
        let (t, mut c) = (Instant::now(), Counter::default());
        assert_eq!(c.press(t, DEFAULT), None);
        assert_eq!(c.press(after(t, 150), DEFAULT), None);
        assert_eq!(c.press(after(t, 300), DEFAULT), Some(3));
        assert_eq!(c.due(after(t, 900)), None);
    }

    #[test]
    fn nothing_waits_when_no_further_press_has_an_action() {
        let (t, mut c) = (Instant::now(), Counter::default());
        assert_eq!(c.press(t, [PLAY_PAUSE, NOTHING, NOTHING]), Some(1));
        assert_eq!(c.press(t, [PLAY_PAUSE, NEXT, NOTHING]), None);
        assert_eq!(c.press(after(t, 100), [PLAY_PAUSE, NEXT, NOTHING]), Some(2));
        assert_eq!(c.press(t, [PLAY_PAUSE, NOTHING, PREVIOUS]), None, "a third press still needs the first to wait");
    }
}
