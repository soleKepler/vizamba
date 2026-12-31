//! Smart fade: where a song goes quiet at its end and how the next one begins, read from its loudness envelope
//! (the levels [`crate::analyze`] already measures; no models, no extra pass), and the join that follows from it.

use crate::LEVELS_PER_SEC;

/// Raised when the measure changes, so cached results of an older one are measured again.
pub const VERSION: u8 = 1;

/// Shares of a song's typical loudness: below the first it is silent, below the second quiet.
const SILENT: f32 = 0.03;
const QUIET: f32 = 0.25;
/// The most any edge is measured as, and the shortest overlap worth making.
const EDGE_MOST_MS: u32 = 30_000;
const FADE_LEAST_MS: u32 = 750;
/// The most silence taken off a song's end.
const CUT_MOST_MS: u32 = 15_000;

/// The quiet ends of one song, in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Edges {
    pub head_silence: u32,
    /// After the silence at the start: how long it stays quiet.
    pub head_quiet: u32,
    /// Before the silence at the end: how long it has already gone quiet.
    pub tail_quiet: u32,
    pub tail_silence: u32,
}

/// The join of two songs: the end of the first that is dropped, then how long both play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Blend {
    pub fade_ms: u32,
    pub cut_ms: u32,
}

impl Edges {
    /// For keeping: head silence, head quiet, tail quiet, tail silence.
    pub fn numbers(self) -> [u32; 4] {
        [self.head_silence, self.head_quiet, self.tail_quiet, self.tail_silence]
    }

    pub fn from_numbers(n: [u32; 4]) -> Self {
        Edges { head_silence: n[0], head_quiet: n[1], tail_quiet: n[2], tail_silence: n[3] }
    }
}

pub fn edges(levels: &[f32]) -> Edges {
    if levels.is_empty() {
        return Edges::default();
    }
    let mut sorted = levels.to_vec();
    sorted.sort_by(f32::total_cmp);
    let typical = sorted[(sorted.len() - 1) * 9 / 10].max(f32::MIN_POSITIVE);
    let ms = |windows: usize| ((windows * 1000 / LEVELS_PER_SEC) as u32).min(EDGE_MOST_MS);
    let run = |it: &mut dyn Iterator<Item = &f32>| {
        let (mut silent, mut quiet) = (0usize, 0usize);
        for &l in it {
            if quiet == 0 && l < typical * SILENT {
                silent += 1;
            } else if l < typical * QUIET {
                quiet += 1;
            } else {
                break;
            }
        }
        (ms(silent), ms(quiet))
    };
    let (head_silence, head_quiet) = run(&mut levels.iter());
    let (tail_silence, tail_quiet) = run(&mut levels.iter().rev());
    Edges { head_silence, head_quiet, tail_quiet, tail_silence }
}

/// How `out` runs into `next`, overlapping at most `most_ms`. `same_run`: they follow each other on one album; if neither
/// goes quiet where they meet (a live or gapless album) they are left to join as they are (`None`).
pub fn blend(out: Edges, next: Edges, most_ms: u32, same_run: bool) -> Option<Blend> {
    if most_ms == 0 {
        return None;
    }
    if same_run && out.tail_quiet + out.tail_silence < FADE_LEAST_MS && next.head_quiet + next.head_silence < FADE_LEAST_MS {
        return None;
    }
    // The longer the first has faded and the slower the next begins, the longer they can share.
    let fade = (out.tail_quiet + next.head_quiet / 2 + next.head_silence).clamp(FADE_LEAST_MS.min(most_ms), most_ms);
    Some(Blend { fade_ms: fade, cut_ms: out.tail_silence.min(CUT_MOST_MS) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(head: &[f32], tail: &[f32]) -> Vec<f32> {
        let mut v = head.to_vec();
        v.extend(std::iter::repeat_n(0.8, 400));
        v.extend_from_slice(tail);
        v
    }

    #[test]
    fn the_quiet_ends_of_a_song_are_measured() {
        let e = edges(&song(&[0.0, 0.0, 0.1, 0.1, 0.1, 0.1], &[0.1; 16].iter().copied().chain([0.0; 8]).collect::<Vec<_>>()));
        assert_eq!((e.head_silence, e.head_quiet, e.tail_quiet, e.tail_silence), (500, 1000, 4000, 2000));
        assert_eq!(edges(&[]), Edges::default());
    }

    #[test]
    fn the_join_follows_the_fade_and_albums_that_run_on_are_left_alone() {
        let loud = edges(&song(&[], &[]));
        let faded = edges(&song(&[], &[0.1; 24].iter().copied().chain([0.0; 8]).collect::<Vec<_>>()));
        assert_eq!(blend(faded, loud, 8000, false), Some(Blend { fade_ms: 6000, cut_ms: 2000 }));
        assert_eq!(blend(faded, loud, 4000, false), Some(Blend { fade_ms: 4000, cut_ms: 2000 }));
        assert_eq!(blend(loud, loud, 8000, false), Some(Blend { fade_ms: 750, cut_ms: 0 }), "an abrupt end gets only a short one");
        assert_eq!(blend(loud, loud, 8000, true), None, "a live album runs on");
        assert!(blend(faded, loud, 8000, true).is_some(), "unless the song fades there");
        assert_eq!(blend(faded, loud, 0, false), None);
    }
}
