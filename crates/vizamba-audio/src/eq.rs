pub const BANDS: usize = 10;
pub const FREQS: [f32; BANDS] = [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
pub const FREQ_LABELS: [&str; BANDS] = ["31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];
pub const Q: f32 = 1.1;
pub const MAX_DB: f32 = 12.0;
pub const FLAT: &str = "Flat";

/// The named equalizer settings (gain in dB per band), shared by the desktop and the Android app.
pub const PRESETS: [(&str, [f32; BANDS]); 8] = [
    (FLAT, [0.0; BANDS]),
    ("Bass boost", [5.0, 4.0, 3.0, 1.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Treble boost", [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.5, 3.0, 4.0, 5.0]),
    ("Vocal", [-2.0, -2.0, -1.0, 1.0, 3.0, 3.0, 2.0, 1.0, 0.0, -1.0]),
    ("Rock", [4.0, 3.0, 2.0, 0.0, -1.0, -1.0, 0.0, 2.0, 3.0, 4.0]),
    ("Electronic", [4.0, 3.0, 1.0, 0.0, -2.0, 2.0, 1.0, 2.0, 3.0, 4.0]),
    ("Acoustic", [3.0, 3.0, 2.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 1.0]),
    ("Loudness", [5.0, 3.0, 0.0, 0.0, -1.0, 0.0, -1.0, 0.0, 3.0, 4.0]),
];

#[derive(Clone, Copy, Default)]
struct Coef {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    active: bool,
}

pub fn peaking(freq: f32, gain_db: f32, rate: f32) -> Option<[f32; 5]> {
    if gain_db.abs() < 0.05 || freq >= rate * 0.45 {
        return None;
    }
    let a = 10f32.powf(gain_db / 40.0);
    let w0 = std::f32::consts::TAU * freq / rate;
    let alpha = w0.sin() / (2.0 * Q);
    let c = w0.cos();
    let a0 = 1.0 + alpha / a;
    Some([(1.0 + alpha * a) / a0, -2.0 * c / a0, (1.0 - alpha * a) / a0, -2.0 * c / a0, (1.0 - alpha / a) / a0])
}

pub struct Equalizer {
    rate: f32,
    on: bool,
    coefs: [Coef; BANDS],
    headroom: f32,
    state: Vec<[[f32; 2]; BANDS]>,
}

impl Equalizer {
    pub fn new(channels: usize, rate: u32) -> Self {
        Self { rate: rate as f32, on: false, coefs: [Coef::default(); BANDS], headroom: 1.0, state: vec![[[0.0; 2]; BANDS]; channels.max(1)] }
    }

    pub fn configure(&mut self, on: bool, gains_db: &[f32; BANDS]) {
        self.on = on;
        let top = gains_db.iter().cloned().fold(0.0f32, f32::max);
        self.headroom = 10f32.powf(-top / 20.0);
        for (i, g) in gains_db.iter().enumerate() {
            self.coefs[i] = match peaking(FREQS[i], g.clamp(-MAX_DB, MAX_DB), self.rate) {
                Some([b0, b1, b2, a1, a2]) => Coef { b0, b1, b2, a1, a2, active: true },
                None => Coef::default(),
            };
        }
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    pub fn process(&mut self, frame: &mut [f32]) {
        if !self.on {
            return;
        }
        for (ch, sample) in frame.iter_mut().enumerate() {
            let Some(z) = self.state.get_mut(ch) else { continue };
            let mut x = *sample * self.headroom;
            for (band, c) in self.coefs.iter().enumerate() {
                if !c.active {
                    continue;
                }
                let y = c.b0 * x + z[band][0];
                z[band][0] = c.b1 * x - c.a1 * y + z[band][1];
                z[band][1] = c.b2 * x - c.a2 * y;
                x = y;
            }
            *sample = x;
        }
    }

    pub fn response_db(&self, freq: f32) -> f32 {
        let w = std::f32::consts::TAU * freq / self.rate;
        let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
        let mut db = 20.0 * self.headroom.log10();
        for c in self.coefs.iter().filter(|c| c.active) {
            let (nr, ni) = (c.b0 + c.b1 * c1 + c.b2 * c2, -(c.b1 * s1 + c.b2 * s2));
            let (dr, di) = (1.0 + c.a1 * c1 + c.a2 * c2, -(c.a1 * s1 + c.a2 * s2));
            db += 10.0 * ((nr * nr + ni * ni) / (dr * dr + di * di)).log10();
        }
        db
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eq_with(gains: [f32; BANDS]) -> Equalizer {
        let mut e = Equalizer::new(2, 48_000);
        e.configure(true, &gains);
        e
    }

    #[test]
    fn a_band_lifts_or_cuts_its_own_frequency_by_its_gain() {
        let mut g = [0.0; BANDS];
        g[5] = 6.0;
        let e = eq_with(g);
        let at_centre = e.response_db(1000.0) - 20.0 * e.headroom.log10();
        assert!((at_centre - 6.0).abs() < 0.3, "{at_centre}");
        assert!(e.response_db(31.0).abs() < 7.0);
        g[5] = -9.0;
        let cut = eq_with(g);
        assert!((cut.response_db(1000.0) + 9.0).abs() < 0.3);
    }

    #[test]
    fn flat_gains_change_nothing_and_a_switched_off_equalizer_passes_audio_through() {
        let mut flat = eq_with([0.0; BANDS]);
        let mut frame = [0.3, -0.2];
        flat.process(&mut frame);
        assert_eq!(frame, [0.3, -0.2]);
        assert!(flat.response_db(1000.0).abs() < 1e-3);
        let mut off = Equalizer::new(2, 48_000);
        let mut g = [0.0; BANDS];
        g[3] = 12.0;
        off.configure(false, &g);
        let mut frame = [0.3, -0.2];
        off.process(&mut frame);
        assert_eq!(frame, [0.3, -0.2]);
    }

    #[test]
    fn boosting_leaves_headroom_so_a_loud_tone_does_not_clip_and_a_filtered_tone_has_the_expected_level() {
        let mut g = [0.0; BANDS];
        g[5] = 12.0;
        let mut e = eq_with(g);
        let mut peak = 0.0f32;
        for i in 0..48_000 {
            let s = (std::f32::consts::TAU * 1000.0 * i as f32 / 48_000.0).sin() * 0.95;
            let mut frame = [s, s];
            e.process(&mut frame);
            if i > 4_800 {
                peak = peak.max(frame[0].abs());
            }
        }
        assert!(peak <= 1.0, "peak {peak}");
        assert!(peak > 0.9, "the boost is cancelled only by the headroom: {peak}");
    }

    #[test]
    fn bands_above_the_hearing_range_of_a_low_sample_rate_are_left_out() {
        assert!(peaking(16_000.0, 6.0, 22_050.0).is_none());
        assert!(peaking(1_000.0, 0.0, 48_000.0).is_none());
        assert!(peaking(1_000.0, 6.0, 48_000.0).is_some());
    }
}
