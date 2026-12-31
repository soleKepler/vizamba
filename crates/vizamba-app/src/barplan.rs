//! What the player bar shows at a given width. Nothing in the bar may be cut off: the controls
//! that do not fit move, one at a time and always in the same order, into the overflow menu, and
//! come back in the opposite order as the bar grows. The play, previous and next buttons and the
//! progress line never leave. Pure data and arithmetic, so the order is easy to test.

/// The controls that can leave the bar, as bits of the mask the overflow menu reads.
pub const SHUFFLE: u16 = 1;
pub const REPEAT: u16 = 2;
pub const LYRICS: u16 = 4;
pub const VOLUME: u16 = 8;
pub const MINI: u16 = 16;
pub const FULL: u16 = 32;
/// Playing on another of the user's devices (shown only while the Activity service is set up).
pub const DEVICES: u16 = 64;
/// The volume slider beside its icon: the volume first shrinks to the icon alone, and only then leaves.
pub const SLIDER: u16 = 128;
pub const RADIO: u16 = 256;

/// The widths (in drawn pixels) the pieces of the bar take.
#[derive(Debug, Clone, Copy)]
pub struct Widths {
    /// The bar's own side padding (both sides together) and the gap between its three blocks.
    pub padding: f32,
    /// The gap between the buttons of the transport, and between the bar's three blocks.
    pub gap: f32,
    pub block: f32,
    /// What the buttons of the transport need: one button with its gap, the play button, and the
    /// least the progress line needs.
    pub slot: f32,
    pub play: f32,
    pub seek_min: f32,
    /// The song block (title and artist), wider with the volume beside it, plus what it gains in a
    /// short bar, and with a cover.
    pub info: f32,
    pub info_wide: f32,
    pub info_extra: f32,
    pub cover: f32,
    /// The right-hand controls, and the gap between them.
    pub button: f32,
    pub volume: f32,
    pub between: f32,
    /// The song's own buttons (star, add to playlist) at the left of the song block, which never leave
    /// (0 when there are none, or when they sit under the song's name), and the combined time label
    /// of a compact bar at the right.
    pub song_buttons: f32,
    pub time: f32,
}

/// The width of the song's own buttons side by side (`count` of them, `gap` apart): star, add to playlist and, when
/// someone can be suggested to, suggest.
pub fn song_buttons_width(count: usize, button: f32, gap: f32) -> f32 {
    count as f32 * button + count.saturating_sub(1) as f32 * gap
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Plan {
    pub cover: bool,
    pub info: bool,
    pub time: bool,
    /// The controls that stay in the bar (bits of `SHUFFLE`...), and the ones that were asked for.
    pub shown: u16,
    pub asked: u16,
    /// Something had to leave, so the overflow button is in the transport.
    pub overflow: bool,
    /// The width of both side blocks (they are equal, so the buttons stay in the middle).
    pub side: f32,
}

impl Plan {
    /// The controls that moved into the overflow menu.
    pub fn hidden(&self) -> u16 {
        self.asked & !self.shown
    }
}

/// How wide the transport is: the play button in the middle, previous (and repeat) to its left,
/// next (and shuffle, and the overflow button) to its right. The two halves are as wide as the
/// wider of them, so the play button is always at the exact middle.
pub fn transport_width(w: &Widths, repeat: bool, shuffle: bool, overflow: bool) -> f32 {
    let half = |extra: usize| w.slot * (1 + extra) as f32 + w.gap * extra as f32;
    let left = half(repeat as usize);
    let right = half(shuffle as usize + overflow as usize);
    w.play + 2.0 * w.gap + 2.0 * left.max(right)
}

/// The order the pieces come into the bar as it grows (the opposite of the order they leave):
/// the song's name, shuffle, repeat, lyrics, volume, the small lyrics window, full screen, the
/// cover, and in a short bar the time.
pub fn plan(bar_w: f32, compact: bool, cover_ok: bool, w: &Widths, skip: u16) -> Plan {
    // `skip`: pieces the bar does not show at all (the lyrics button while the widget shortcut stands for the lyrics).
    let asked = (SHUFFLE | REPEAT | LYRICS | VOLUME | MINI | FULL | DEVICES | RADIO) & !skip;
    let room = bar_w - w.padding;
    let seek = if compact { 0.0 } else { w.seek_min };
    let try_with = |overflow: bool| -> (Plan, bool) {
        let mut p = Plan { overflow, asked, ..Plan::default() };
        // The song's buttons and the time label are always there; everything else is added to them.
        let mut right = if compact { w.time } else { 0.0 };
        let mut left = w.song_buttons;
        let mut all = true;
        p.time = compact;
        let fits = |l: f32, r: f32, shuffle: bool, repeat: bool| {
            let centre = transport_width(w, repeat, shuffle, overflow).max(seek);
            let side = l.max(r);
            centre + if side > 0.0 { 2.0 * side + 2.0 * w.block } else { 0.0 } <= room
        };
        let right_add = |r: f32, x: f32| r + if r > 0.0 { w.between } else { 0.0 } + x;
        // The song's name first.
        let name = w.song_buttons + w.info + if compact { w.info_extra } else { 0.0 };
        if fits(name, right, false, false) {
            left = name;
            p.info = true;
        } else {
            p.side = left.max(right);
            return (p, false);
        }
        // Then, one at a time and in this order, each of the others; the first that does not fit stops the rest.
        // (The volume's slider comes last: it is the first thing to give way, so the smaller controls are not held back by it.)
        let order: &[u16] = &[SHUFFLE, REPEAT, LYRICS, VOLUME, MINI, FULL, DEVICES, RADIO, SLIDER];
        let mut stopped = false;
        for &bit in order {
            if skip & bit != 0 {
                continue;
            }
            if stopped {
                all = false;
                continue;
            }
            let (shuffle, repeat) = (p.shown & SHUFFLE != 0 || bit == SHUFFLE, p.shown & REPEAT != 0 || bit == REPEAT);
            let (new_left, new_right) = match bit {
                LYRICS | MINI | FULL | DEVICES | RADIO => (left, right_add(right, w.button)),
                VOLUME => (left, right_add(right, w.button)),
                SLIDER => (left.max(w.info_wide + if compact { w.info_extra } else { 0.0 }), right + (w.volume - w.button)),
                _ => (left, right),
            };
            if fits(new_left, new_right, shuffle, repeat) {
                left = new_left;
                right = new_right;
                p.shown |= bit;
            } else {
                stopped = true;
                all = false;
            }
        }
        let (shuffle, repeat) = (p.shown & SHUFFLE != 0, p.shown & REPEAT != 0);
        // The cover widens the song block; the time (short bars) joins the right block.
        if !stopped && cover_ok && !compact {
            if fits(left.max(w.cover), right, shuffle, repeat) {
                left = left.max(w.cover);
                p.cover = true;
            } else {
                all = false;
            }
        }
        p.side = left.max(right);
        (p, all)
    };
    let (full, all) = try_with(false);
    if all || full.hidden() == 0 {
        return full;
    }
    try_with(true).0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The widths the bar really uses: its buttons shrink in a bar narrower than 480 px, and a compact
    /// bar has less padding and the song's buttons beside its name.
    fn widths_at(bar_w: f32, compact: bool) -> Widths {
        Widths {
            slot: if bar_w < 480.0 { 36.0 } else { 44.0 },
            padding: if compact { 32.0 } else { 48.0 },
            block: if compact { 16.0 } else { 24.0 },
            song_buttons: if compact { 72.0 } else { 0.0 },
            ..widths()
        }
    }

    fn widths() -> Widths {
        Widths { padding: 48.0, gap: 8.0, block: 24.0, slot: 48.0, play: 48.0, seek_min: 172.0, info: 152.0, info_wide: 228.0, info_extra: 60.0, cover: 300.0, button: 32.0, volume: 204.0, between: 12.0, song_buttons: 72.0, time: 72.0 }
    }

    /// Everything the plan shows adds up to no more than the bar has.
    fn needed(p: &Plan, w: &Widths, compact: bool) -> f32 {
        let centre = transport_width(w, p.shown & REPEAT != 0, p.shown & SHUFFLE != 0, p.overflow).max(if compact { 0.0 } else { w.seek_min });
        centre + if p.side > 0.0 { 2.0 * p.side + 2.0 * w.block } else { 0.0 }
    }

    #[test]
    fn the_narrowest_bar_keeps_play_previous_next_and_the_progress_and_nothing_overflows_its_width() {
        let w = widths_at(448.0, true);
        let p = plan(448.0, true, false, &w, 0);
        assert!(p.overflow && p.shown == 0 && !p.info);
        assert!(needed(&p, &w, true) <= 448.0 - w.padding);
    }

    #[test]
    fn what_stays_is_always_the_first_of_the_order_so_controls_leave_one_way_and_return_the_other() {
        let order = [SHUFFLE, REPEAT, LYRICS, VOLUME, MINI, FULL, DEVICES, RADIO, SLIDER];
        let mut last = u16::MAX;
        for width in (448..1400).rev().step_by(4) {
            let w = widths_at(width as f32, false);
            let p = plan(width as f32, false, true, &w, 0);
            assert!(needed(&p, &w, false) <= width as f32 - w.padding + 0.01, "{width}: {p:?}");
            assert!(p.shown & !last == 0, "a control came back while the bar shrank at {width}");
            // The ones that stay are a run from the start of the order: no gaps.
            let run = order.iter().take_while(|b| p.shown & **b != 0).fold(0, |a, b| a | b);
            assert_eq!(run, p.shown, "{width}: {p:?}");
            last = p.shown;
        }
    }

    #[test]
    fn a_wide_bar_shows_everything_and_no_overflow_button() {
        let w = widths();
        let p = plan(1400.0, false, true, &w, 0);
        assert_eq!(p.shown, SHUFFLE | REPEAT | LYRICS | VOLUME | SLIDER | MINI | FULL | DEVICES | RADIO);
        assert!(!p.overflow && p.info && p.cover);
    }

    #[test]
    fn a_short_bar_never_overflows_its_width_either() {
        for width in (448..1400).step_by(4) {
            let w = widths_at(width as f32, true);
            let p = plan(width as f32, true, false, &w, 0);
            assert!(!p.cover);
            assert!(needed(&p, &w, true) - 0.01 <= width as f32 - w.padding || p.side == 0.0, "{width}: {p:?}");
        }
    }

    #[test]
    fn the_songs_buttons_are_counted_with_a_gap_between_and_three_fit_from_the_suggest_width_up() {
        assert_eq!(song_buttons_width(2, 32.0, 8.0), 72.0);
        assert_eq!(song_buttons_width(3, 32.0, 8.0), 112.0);
        assert_eq!(song_buttons_width(0, 32.0, 8.0), 0.0);
        // With the suggest button the song's buttons are wider; from `BAR_SUGGEST_MIN_W` up they never leave and nothing overflows the bar.
        for width in (crate::ui::theme::size::BAR_SUGGEST_MIN_W as i32..1400).step_by(4) {
            let w = Widths { song_buttons: 112.0, ..widths_at(width as f32, true) };
            let p = plan(width as f32, true, false, &w, 0);
            assert!(needed(&p, &w, true) - 0.01 <= width as f32 - w.padding, "{width}: {p:?}");
            assert!(p.side >= 112.0, "{width}: the buttons are always there");
        }
    }
}
