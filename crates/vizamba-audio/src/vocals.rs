use std::sync::Arc;

use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};

pub const ALGORITHM: u8 = 1;

const FRAME_SECS: f32 = 0.025;
const VOICE_LOW_HZ: f32 = 200.0;
const VOICE_HIGH_HZ: f32 = 4000.0;
const SILENCE_DB: f32 = 45.0;
const LEVEL_PERCENTILE: f32 = 0.95;
const MAX_ACTIVE_FRACTION: f32 = 0.97;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Params {
    pub on: f32,
    pub off: f32,
    pub min_run_ms: u32,
    pub fill_gap_ms: u32,
}

impl Default for Params {
    fn default() -> Self {
        Params { on: 0.40, off: 0.30, min_run_ms: 150, fill_gap_ms: 350 }
    }
}

impl Params {
    pub fn from_env() -> (Params, bool) {
        let mut p = Params::default();
        let mut overridden = false;
        for (name, slot) in [("VIZAMBA_VOCAL_ON", &mut p.on), ("VIZAMBA_VOCAL_OFF", &mut p.off)] {
            if let Some(v) = std::env::var(name).ok().and_then(|v| v.trim().parse::<f32>().ok()) {
                *slot = v.clamp(0.0, 1.0);
                overridden = true;
            }
        }
        if p.off > p.on {
            p.off = p.on;
        }
        (p, overridden)
    }
}

#[derive(Clone, Copy)]
struct Frame {
    total: f32,
    voice_mid: f32,
    voice_side: f32,
}

pub struct Detector {
    rate: u32,
    len: usize,
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    mid: Vec<f32>,
    side: Vec<f32>,
    filled: usize,
    spectrum: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    low_bin: usize,
    high_bin: usize,
    frames: Vec<Frame>,
}

impl Detector {
    pub fn new(rate: u32) -> Detector {
        let target = (rate.max(8000) as f32 * FRAME_SECS).log2().round().clamp(8.0, 13.0);
        let len = 1usize << target as u32;
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(len);
        let window = (0..len).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / len as f32).cos()).collect();
        let bin = |hz: f32| ((hz * len as f32 / rate.max(1) as f32).round() as usize).min(len / 2);
        Detector {
            rate,
            len,
            spectrum: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            fft,
            window,
            mid: vec![0.0; len],
            side: vec![0.0; len],
            filled: 0,
            low_bin: bin(VOICE_LOW_HZ),
            high_bin: bin(VOICE_HIGH_HZ),
            frames: Vec::new(),
        }
    }

    pub fn push(&mut self, left: f32, right: f32) {
        self.mid[self.filled] = (left + right) * 0.5;
        self.side[self.filled] = (left - right) * 0.5;
        self.filled += 1;
        if self.filled == self.len {
            self.flush();
        }
    }

    fn energies(&mut self, side: bool) -> (f32, f32) {
        let source = if side { &mut self.side } else { &mut self.mid };
        for (x, w) in source.iter_mut().zip(&self.window) {
            *x *= w;
        }
        if self.fft.process_with_scratch(source, &mut self.spectrum, &mut self.scratch).is_err() {
            return (0.0, 0.0);
        }
        let mut total = 0.0;
        let mut voice = 0.0;
        for (k, c) in self.spectrum.iter().enumerate() {
            let e = c.norm_sqr();
            total += e;
            if k >= self.low_bin && k <= self.high_bin {
                voice += e;
            }
        }
        (total, voice)
    }

    fn flush(&mut self) {
        let (mid_total, mid_voice) = self.energies(false);
        let (side_total, side_voice) = self.energies(true);
        self.frames.push(Frame { total: mid_total + side_total, voice_mid: mid_voice, voice_side: side_voice });
        self.filled = 0;
    }

    pub fn finish(self, params: Params) -> Vec<(u32, u32)> {
        spans(&self.frames, self.rate, self.len, params)
    }
}

fn score(f: &Frame) -> f32 {
    if f.total <= 0.0 {
        return 0.0;
    }
    let voice = f.voice_mid + f.voice_side;
    let share = (f.voice_mid / f.total).clamp(0.0, 1.0);
    let centre = if voice > 0.0 { f.voice_mid / voice } else { 1.0 };
    share * (0.5 + 0.5 * centre)
}

fn spans(frames: &[Frame], rate: u32, len: usize, p: Params) -> Vec<(u32, u32)> {
    if frames.is_empty() || rate == 0 {
        return Vec::new();
    }
    let mut levels: Vec<f32> = frames.iter().map(|f| f.total).filter(|t| *t > 0.0).collect();
    if levels.is_empty() {
        return Vec::new();
    }
    levels.sort_by(|a, b| a.total_cmp(b));
    let reference = levels[((levels.len() - 1) as f32 * LEVEL_PERCENTILE) as usize];
    let floor = reference * 10f32.powf(-SILENCE_DB / 10.0);
    let frame_ms = len as f32 * 1000.0 / rate as f32;
    let at = |i: usize| (i as f32 * frame_ms).round() as u32;

    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut open: Option<usize> = None;
    for (i, f) in frames.iter().enumerate() {
        let s = if f.total < floor { 0.0 } else { score(f) };
        match open {
            None if s >= p.on => open = Some(i),
            Some(start) if s < p.off => {
                runs.push((start, i));
                open = None;
            }
            _ => {}
        }
    }
    if let Some(start) = open {
        runs.push((start, frames.len()));
    }

    let min_run = (p.min_run_ms as f32 / frame_ms).ceil() as usize;
    runs.retain(|(a, b)| b - a >= min_run.max(1));
    let fill = (p.fill_gap_ms as f32 / frame_ms).ceil() as usize;
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for run in runs {
        match merged.last_mut() {
            Some(last) if run.0 - last.1 < fill => last.1 = run.1,
            _ => merged.push(run),
        }
    }

    let active: usize = merged.iter().map(|(a, b)| b - a).sum();
    if active as f32 > frames.len() as f32 * MAX_ACTIVE_FRACTION {
        return Vec::new();
    }
    merged.into_iter().map(|(a, b)| (at(a), at(b))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 44100;

    fn run(seconds: f32, mut sample: impl FnMut(usize) -> (f32, f32), params: Params) -> Vec<(u32, u32)> {
        let mut d = Detector::new(RATE);
        for i in 0..(seconds * RATE as f32) as usize {
            let (l, r) = sample(i);
            d.push(l, r);
        }
        d.finish(params)
    }

    fn tone(hz: f32, i: usize) -> f32 {
        (std::f32::consts::TAU * hz * i as f32 / RATE as f32).sin() * 0.3
    }

    fn noise(i: usize) -> f32 {
        let x = (i as u32).wrapping_mul(2654435761).rotate_left(13) ^ 0x9E3779B9;
        ((x % 2000) as f32 / 1000.0 - 1.0) * 0.1
    }

    #[test]
    fn a_centred_voice_band_tone_over_bass_is_found_where_it_is() {
        let spans = run(6.0, |i| {
            let t = i as f32 / RATE as f32;
            let bass = tone(60.0, i);
            let voice = if (2.0..4.0).contains(&t) { tone(800.0, i) * 2.0 } else { 0.0 };
            (bass + voice, bass + voice)
        }, Params::default());
        assert_eq!(spans.len(), 1, "{spans:?}");
        assert!((1900..=2100).contains(&spans[0].0) && (3900..=4100).contains(&spans[0].1), "{spans:?}");
    }

    #[test]
    fn bass_alone_is_never_vocal() {
        let spans = run(3.0, |i| (tone(60.0, i), tone(60.0, i)), Params::default());
        assert!(spans.is_empty());
    }

    #[test]
    fn a_voice_band_tone_in_one_channel_only_scores_lower_than_a_centred_one() {
        let centred = Frame { total: 1.0, voice_mid: 0.8, voice_side: 0.0 };
        let wide = Frame { total: 1.0, voice_mid: 0.4, voice_side: 0.4 };
        assert!(score(&centred) > score(&wide));
    }

    #[test]
    fn mono_works_like_a_centred_stereo_file() {
        let stereo = run(4.0, |i| (tone(900.0, i), tone(900.0, i)), Params::default());
        let mut d = Detector::new(RATE);
        for i in 0..(4.0 * RATE as f32) as usize {
            d.push(tone(900.0, i), tone(900.0, i));
        }
        assert_eq!(d.finish(Params::default()), stereo);
    }

    #[test]
    fn silence_and_very_quiet_songs_give_no_spans_or_scale_with_the_song() {
        assert!(run(3.0, |_| (0.0, 0.0), Params::default()).is_empty());
        let quiet = run(4.0, |i| (tone(900.0, i) * 0.001, tone(900.0, i) * 0.001), Params::default());
        let loud = run(4.0, |i| (tone(900.0, i), tone(900.0, i)), Params::default());
        assert_eq!(quiet, loud);
    }

    #[test]
    fn a_short_pause_between_words_is_filled_and_a_click_is_dropped() {
        let spans = run(6.0, |i| {
            let t = i as f32 / RATE as f32;
            let on = (1.0..2.0).contains(&t) || (2.2..3.0).contains(&t) || (4.0..4.05).contains(&t);
            let v = if on { tone(800.0, i) } else { 0.0 };
            (v, v)
        }, Params::default());
        assert_eq!(spans.len(), 1, "{spans:?}");
        assert!(spans[0].0 >= 950 && spans[0].1 <= 3050, "{spans:?}");
    }

    #[test]
    fn a_file_that_looks_vocal_everywhere_is_not_trusted() {
        let spans = run(5.0, |i| (tone(900.0, i) + noise(i) * 0.1, tone(900.0, i)), Params::default());
        assert!(spans.is_empty());
    }

    #[test]
    fn other_sample_rates_pick_a_sensible_frame() {
        assert_eq!(Detector::new(48000).len, 1024);
        assert_eq!(Detector::new(22050).len, 512);
        assert_eq!(Detector::new(96000).len, 2048);
    }
}
