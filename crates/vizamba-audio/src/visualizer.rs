pub const FFT_LEN: usize = 2048;
pub const BANDS: usize = 40;
pub const WAVE_POINTS: usize = 160;
const LOW_HZ: f32 = 40.0;
const HIGH_HZ: f32 = 16_000.0;
const FLOOR_DB: f32 = -72.0;
const CEIL_DB: f32 = -14.0;
/// How much brighter each octave is made towards the treble (music falls off towards it), and how much of the A-weighting
/// (the ear's own curve: low tones are heard less) is mixed in. Together they lift the middle and the treble by about 16 dB
/// over the lowest band, so the picture is not all bass, without taking the bass away.
const TILT_DB_PER_OCTAVE: f32 = 1.1;
const EAR_SHARE: f32 = 0.25;
/// How the bars move: a rise takes about `ATTACK_SECS`; a fall is `FALL_BASE` a second plus `FALL_GRAVITY` times the square of
/// the height, so a high bar drops faster than a low one (gravity) and nothing hangs.
pub const ATTACK_SECS: f32 = 0.02;
pub const FALL_BASE: f32 = 0.35;
pub const FALL_GRAVITY: f32 = 1.6;
/// Each band takes this share of its neighbours' (left and right), so one spike does not stand alone.
const NEIGHBOUR_SHARE: f32 = 0.15;

/// The A-weighting at `hz` in dB (the standard curve, 0 dB at 1 kHz).
pub fn a_weight_db(hz: f32) -> f32 {
    let f2 = hz * hz;
    let ra = 12194.0f32.powi(2) * f2 * f2 / ((f2 + 20.6f32.powi(2)) * ((f2 + 107.7f32.powi(2)) * (f2 + 737.9f32.powi(2))).sqrt() * (f2 + 12194.0f32.powi(2)));
    20.0 * ra.max(1e-9).log10() + 2.0
}

/// What a band at `hz` is lifted by, in dB (0 at the lowest band).
pub fn weight_db(hz: f32) -> f32 {
    TILT_DB_PER_OCTAVE * (hz / LOW_HZ).log2() + EAR_SHARE * (a_weight_db(hz) - a_weight_db(LOW_HZ))
}

fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let angle = -std::f32::consts::TAU / len as f32;
        let (wr, wi) = (angle.cos(), angle.sin());
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let next = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = next;
            }
        }
        len <<= 1;
    }
}

/// The one analysis every way of drawing shares: a single FFT of `FFT_LEN` samples per step into `BANDS` bands. Its buffers
/// are made once and reused, so a step allocates nothing. The samples come from the player's ring of atomics
/// (`Player::scope`), which the audio thread writes without ever waiting for the reader.
pub struct Analyzer {
    re: Vec<f32>,
    im: Vec<f32>,
    mags: Vec<f32>,
    window: Vec<f32>,
    /// The latest samples, which `Player::scope` fills.
    pub samples: Vec<f32>,
}

impl Default for Analyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl Analyzer {
    pub fn new() -> Self {
        let n = FFT_LEN;
        let window = (0..n).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (n - 1) as f32).cos()).collect();
        Analyzer { re: vec![0.0; n], im: vec![0.0; n], mags: vec![0.0; n / 2], window, samples: vec![0.0; n] }
    }

    /// The bands (0 to 1, a low pitch first) of `self.samples` at `rate` Hz.
    pub fn bands(&mut self, rate: f32, out: &mut [f32]) {
        let n = FFT_LEN;
        for i in 0..n {
            self.re[i] = self.samples[i] * self.window[i];
            self.im[i] = 0.0;
        }
        fft(&mut self.re, &mut self.im);
        for i in 0..n / 2 {
            self.mags[i] = (self.re[i] * self.re[i] + self.im[i] * self.im[i]).sqrt() / (n as f32 / 4.0);
        }
        let bin_hz = rate.max(1.0) / n as f32;
        let edge = |k: f32| LOW_HZ * (HIGH_HZ / LOW_HZ).powf(k / BANDS as f32);
        let top = (n / 2 - 1) as f32;
        let mut raw = [0.0f32; BANDS];
        for (b, o) in raw.iter_mut().enumerate() {
            let (f0, f1) = (edge(b as f32), edge(b as f32 + 1.0));
            let centre = (f0 * f1).sqrt();
            let (x0, x1) = (f0 / bin_hz, f1 / bin_hz);
            let mag = if x1 - x0 < 1.0 {
                // A band narrower than one bin (the lowest ones): read the spectrum between the two bins round its middle,
                // so neighbouring low bands differ instead of repeating one bin.
                let x = (centre / bin_hz).clamp(1.0, top);
                let (i, t) = (x.floor() as usize, x.fract());
                self.mags[i] * (1.0 - t) + self.mags[(i + 1).min(n / 2 - 1)] * t
            } else {
                let lo = (x0.round() as usize).clamp(1, n / 2 - 1);
                let hi = (x1.round() as usize).clamp(lo + 1, n / 2);
                let slice = &self.mags[lo..hi];
                let peak = slice.iter().cloned().fold(0.0f32, f32::max);
                let rms = (slice.iter().map(|m| m * m).sum::<f32>() / slice.len() as f32).sqrt();
                0.5 * peak + 0.5 * rms.max(peak * 0.5)
            };
            let db = 20.0 * (mag + 1e-7).log10() + weight_db(centre);
            *o = ((db - FLOOR_DB) / (CEIL_DB - FLOOR_DB)).clamp(0.0, 1.0);
        }
        for (b, o) in out.iter_mut().enumerate().take(BANDS) {
            let (left, right) = (raw[b.saturating_sub(1)], raw[(b + 1).min(BANDS - 1)]);
            *o = (raw[b] * (1.0 - 2.0 * NEIGHBOUR_SHARE) + (left + right) * NEIGHBOUR_SHARE).max(raw[b] * 0.8).min(1.0);
        }
    }
}

pub fn spectrum(samples: &[f32], rate: f32) -> Vec<f32> {
    let mut a = Analyzer::new();
    let take = samples.len().min(FFT_LEN);
    a.samples[FFT_LEN - take..].copy_from_slice(&samples[samples.len() - take..]);
    let mut out = vec![0.0; BANDS];
    a.bands(rate, &mut out);
    out
}

pub fn wave(samples: &[f32]) -> Vec<f32> {
    let mut out = Vec::new();
    wave_into(samples, &mut out);
    out
}

/// The wave drawn from the last half of `samples`, starting at a rising edge so the picture stands still, into `out`
/// (which keeps its room between steps).
pub fn wave_into(samples: &[f32], out: &mut Vec<f32>) {
    out.clear();
    let span = samples.len() / 2;
    if span < WAVE_POINTS {
        out.resize(WAVE_POINTS, 0.0);
        return;
    }
    let start = (1..samples.len() - span).find(|&i| samples[i - 1] <= 0.0 && samples[i] > 0.0).unwrap_or(0).min(samples.len() - span);
    out.extend((0..WAVE_POINTS).map(|p| {
        let from = start + p * span / WAVE_POINTS;
        let to = (start + (p + 1) * span / WAVE_POINTS).max(from + 1);
        let slice = &samples[from..to];
        (slice.iter().sum::<f32>() / slice.len() as f32 * 1.6).clamp(-1.0, 1.0)
    }));
}

/// One step `dt` long of the shown bands towards the `target`: a quick rise, and a fall that speeds up with the height.
pub fn smooth(shown: &mut Vec<f32>, target: &[f32], dt: f32) {
    if shown.len() != target.len() {
        *shown = vec![0.0; target.len()];
    }
    let attack = 1.0 - (-dt / ATTACK_SECS).exp();
    for (s, t) in shown.iter_mut().zip(target) {
        *s = if t > s { *s + (t - *s) * attack } else { (*s - dt * (FALL_BASE + FALL_GRAVITY * *s * *s)).max(*t) };
    }
}

/// How long a peak cap stays where it was before it falls, and how fast it speeds up falling (shares of the height per second
/// squared).
pub const CAP_HOLD_SECS: f32 = 0.35;
pub const CAP_GRAVITY: f32 = 2.4;

/// Peak caps: each stays at the highest its band has reached for `CAP_HOLD_SECS`, then falls with gravity, never below the band.
#[derive(Clone, Default)]
pub struct Caps {
    pub level: Vec<f32>,
    hold: Vec<f32>,
    speed: Vec<f32>,
}

impl Caps {
    pub fn step(&mut self, bands: &[f32], dt: f32) {
        if self.level.len() != bands.len() {
            self.level = vec![0.0; bands.len()];
            self.hold = vec![0.0; bands.len()];
            self.speed = vec![0.0; bands.len()];
        }
        for (i, b) in bands.iter().enumerate() {
            if *b >= self.level[i] {
                (self.level[i], self.hold[i], self.speed[i]) = (*b, CAP_HOLD_SECS, 0.0);
            } else if self.hold[i] > 0.0 {
                self.hold[i] -= dt;
            } else {
                self.speed[i] += CAP_GRAVITY * dt;
                self.level[i] = (self.level[i] - self.speed[i] * dt).max(*b);
            }
        }
    }

    pub fn silent(&self) -> bool {
        self.level.iter().all(|l| *l <= 0.0)
    }
}

/// A slow automatic gain (like cava's autosens): a quiet recording is lifted towards `TARGET` and a loud one is left as it is.
/// It follows the loudest band slowly, so a song's own dynamics are kept.
#[derive(Clone)]
pub struct Gain {
    pub gain: f32,
    peak: f32,
}

impl Default for Gain {
    fn default() -> Self {
        Gain { gain: 1.0, peak: 0.0 }
    }
}

impl Gain {
    pub const TARGET: f32 = 0.8;
    pub const MAX: f32 = 2.0;
    /// The loudest band is followed up in `RISE_SECS` and down in `FALL_SECS`; the gain itself moves in `GAIN_SECS`.
    const RISE_SECS: f32 = 0.4;
    const FALL_SECS: f32 = 8.0;
    const GAIN_SECS: f32 = 3.0;
    /// Below this the picture is silence: no lifting of the noise floor.
    const GATE: f32 = 0.05;

    pub fn apply(&mut self, bands: &mut [f32], dt: f32) {
        let loudest = bands.iter().cloned().fold(0.0f32, f32::max);
        let rate = if loudest > self.peak { Self::RISE_SECS } else { Self::FALL_SECS };
        self.peak += (loudest - self.peak) * (1.0 - (-dt / rate).exp());
        let want = if self.peak > Self::GATE { (Self::TARGET / self.peak).clamp(1.0, Self::MAX) } else { 1.0 };
        self.gain += (want - self.gain) * (1.0 - (-dt / Self::GAIN_SECS).exp());
        for b in bands.iter_mut() {
            *b = (*b * self.gain).min(1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(hz: f32, rate: f32, n: usize) -> Vec<f32> {
        (0..n).map(|i| (std::f32::consts::TAU * hz * i as f32 / rate).sin() * 0.5).collect()
    }

    #[test]
    fn silence_draws_nothing_and_a_tone_lights_the_band_it_is_in() {
        assert!(spectrum(&vec![0.0; FFT_LEN], 48_000.0).iter().all(|v| *v == 0.0));
        let s = spectrum(&sine(1000.0, 48_000.0, FFT_LEN), 48_000.0);
        assert_eq!(s.len(), BANDS);
        let top = s.iter().cloned().enumerate().fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a }).0;
        let expected = ((1000.0f32 / LOW_HZ).ln() / (HIGH_HZ / LOW_HZ).ln() * BANDS as f32) as usize;
        assert!(top.abs_diff(expected) <= 1, "peak in band {top}, expected about {expected}");
        assert!(s[top] > 0.5);
        assert!(s.iter().all(|v| (0.0..=1.0).contains(v)));
    }

    #[test]
    fn a_louder_tone_draws_taller() {
        let quiet: Vec<f32> = sine(500.0, 48_000.0, FFT_LEN).iter().map(|x| x * 0.1).collect();
        let loud = sine(500.0, 48_000.0, FFT_LEN);
        assert!(spectrum(&loud, 48_000.0).iter().cloned().fold(0.0, f32::max) > spectrum(&quiet, 48_000.0).iter().cloned().fold(0.0, f32::max));
    }

    #[test]
    fn the_wave_has_a_fixed_number_of_points_in_range_and_starts_at_a_rising_edge() {
        let w = wave(&sine(200.0, 48_000.0, 4096));
        assert_eq!(w.len(), WAVE_POINTS);
        assert!(w.iter().all(|v| (-1.0..=1.0).contains(v)));
        assert!(w[0].abs() < 0.2, "it starts near zero: a steady picture");
        assert_eq!(wave(&[0.0; 10]), vec![0.0; WAVE_POINTS]);
    }

    #[test]
    fn the_weighting_lifts_the_middle_and_treble_over_the_bass_and_stays_in_bounds() {
        assert_eq!(weight_db(LOW_HZ), 0.0);
        let mut last = -1.0;
        for hz in [40.0, 100.0, 250.0, 1000.0, 4000.0, 16000.0] {
            let w = weight_db(hz);
            assert!((0.0..=20.0).contains(&w), "{hz}: {w}");
            assert!(w > last - 3.0, "no big dip between {hz} and the one before");
            last = w;
        }
        assert!(weight_db(1000.0) > weight_db(100.0));
        // The standard curve: 0 dB at 1 kHz, about -19 dB at 100 Hz.
        assert!(a_weight_db(1000.0).abs() < 0.1);
        assert!((a_weight_db(100.0) + 19.1).abs() < 0.5);
    }

    #[test]
    fn the_lowest_bands_differ_from_one_another_though_they_are_narrower_than_a_bin() {
        // A tone at 55 Hz lights its own band most and the one a whole octave up hardly at all.
        let quiet: Vec<f32> = sine(55.0, 48_000.0, FFT_LEN).iter().map(|x| x * 0.02).collect();
        let s = spectrum(&quiet, 48_000.0);
        let at = |hz: f32| ((hz / LOW_HZ).ln() / (HIGH_HZ / LOW_HZ).ln() * BANDS as f32) as usize;
        assert!(s[at(55.0)] > s[at(110.0)] + 0.2, "{:?}", &s[..12]);
        let distinct = s[..6].windows(2).filter(|w| (w[0] - w[1]).abs() > 1e-4).count();
        assert!(distinct >= 3, "the lowest bands are not copies of one bin: {:?}", &s[..6]);
    }

    #[test]
    fn peak_caps_hold_then_fall_and_never_sink_into_the_bar() {
        let mut caps = Caps::default();
        caps.step(&[0.8, 0.2], 0.025);
        assert_eq!(caps.level, vec![0.8, 0.2]);
        // Held where they were for a while although the bars dropped.
        for _ in 0..8 {
            caps.step(&[0.1, 0.1], 0.025);
        }
        assert_eq!(caps.level[0], 0.8);
        // Then they fall, faster and faster, but not through the bar.
        let mut last = 0.8;
        let mut drops = Vec::new();
        for _ in 0..60 {
            caps.step(&[0.1, 0.1], 0.025);
            drops.push(last - caps.level[0]);
            last = caps.level[0];
            assert!(caps.level[0] >= 0.1 - 1e-6);
        }
        assert!(drops[20] > drops[2], "gravity: the fall speeds up");
        assert!((caps.level[0] - 0.1).abs() < 1e-6, "it has come to rest on the bar");
        for _ in 0..80 {
            caps.step(&[0.0, 0.0], 0.025);
        }
        assert!(caps.silent());
    }

    #[test]
    fn the_gain_lifts_a_quiet_song_leaves_a_loud_one_and_ignores_silence() {
        let mut quiet = Gain::default();
        let mut bands = [0.3f32; 8];
        for _ in 0..2000 {
            bands = [0.3; 8];
            quiet.apply(&mut bands, 0.025);
        }
        assert!(bands[0] > 0.5 && quiet.gain > 1.5 && quiet.gain <= Gain::MAX + 1e-3, "{} {}", bands[0], quiet.gain);
        let mut loud = Gain::default();
        for _ in 0..400 {
            bands = [0.95; 8];
            loud.apply(&mut bands, 0.025);
        }
        assert!((loud.gain - 1.0).abs() < 0.01);
        assert!(bands.iter().all(|b| *b <= 1.0));
        let mut silent = Gain::default();
        for _ in 0..400 {
            bands = [0.0; 8];
            silent.apply(&mut bands, 0.025);
        }
        assert!(bands.iter().all(|b| *b == 0.0) && silent.gain == 1.0);
    }

    #[test]
    fn bars_rise_fast_and_fall_slowly() {
        let mut shown = vec![0.0; 3];
        smooth(&mut shown, &[1.0, 0.0, 0.5], 0.016);
        assert!(shown[0] > 0.5 && shown[1] == 0.0);
        let before = shown[0];
        smooth(&mut shown, &[0.0, 0.0, 0.0], 0.016);
        assert!(shown[0] < before && shown[0] > before - 0.1, "it falls a little each frame, not at once");
        // A high bar falls faster than a low one.
        let (mut high, mut low) = (vec![0.9], vec![0.2]);
        smooth(&mut high, &[0.0], 0.016);
        smooth(&mut low, &[0.0], 0.016);
        assert!(0.9 - high[0] > 2.0 * (0.2 - low[0]));
    }
}
