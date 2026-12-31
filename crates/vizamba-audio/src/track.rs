#![allow(clippy::needless_range_loop)]

use std::collections::VecDeque;
use std::sync::Arc;

use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};

pub const ALGORITHM: u8 = 6;
pub const ONSET_CANDIDATES: usize = 5;
pub const ONSET_MIX: [f32; ONSET_CANDIDATES] = [1.0, 0.0, 0.0, 0.0, 0.0];
pub const FEATURES: usize = 5;

const N: usize = 1024;
const HOP: usize = 256;
const BINS: usize = 257;
const MEDIAN_T: usize = 41;
const MEDIAN_F: usize = 17;
const CENTRE_POWER: i32 = 8;
const PITCH_LOW_HZ: f32 = 80.0;
const PITCH_CELL_CENTS: f32 = 20.0;
const PITCH_CELLS: usize = 227;
const HARMONICS: usize = 10;
const HARMONIC_DECAY: f32 = 0.8;
const SPREAD_CELLS: i32 = 5;
const PEAK_FLOOR: f32 = 0.01;
const FLUX_LOG_GAIN: f32 = 1000.0;
pub const ONSET_DELTA: f32 = 1.0;
pub const MIN_ONSET_GAP_S: f32 = 0.15;

#[derive(Debug, Clone, Copy)]
pub struct TrackParams {
    pub hpss: bool,
    pub enabled: bool,
}

impl Default for TrackParams {
    fn default() -> Self {
        TrackParams { hpss: true, enabled: true }
    }
}

#[derive(Debug, Clone, Default)]
pub struct VocalTrack {
    pub fps: f32,
    pub t0: f32,
    pub mono: bool,
    pub feats: Vec<[f32; FEATURES]>,
    pub onsets: Vec<(f32, f32)>,
    pub flux: Vec<f32>,
    pub cands: Vec<Vec<f32>>,
}

impl VocalTrack {
    pub fn with_onsets(mut self, delta: f32, gap_s: f32) -> VocalTrack {
        self.onsets = pick_onsets(&self.flux, self.fps, self.t0, delta, gap_s);
        self
    }

    pub fn with_mix(mut self, weights: [f32; ONSET_CANDIDATES], delta: f32, gap_s: f32) -> VocalTrack {
        if self.cands.len() == ONSET_CANDIDATES {
            self.flux = mix_candidates(&self.cands, &weights);
        }
        self.with_onsets(delta, gap_s)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&self.fps.to_le_bytes());
        out.extend_from_slice(&self.t0.to_le_bytes());
        out.push(self.mono as u8);
        out.extend_from_slice(&(self.feats.len() as u32).to_le_bytes());
        for f in self.flux.iter().chain(self.cands.iter().flatten()) {
            out.extend_from_slice(&f.to_le_bytes());
        }
        for row in &self.feats {
            for x in row {
                out.extend_from_slice(&x.to_le_bytes());
            }
        }
        out
    }

    pub fn to_compact(&self) -> Vec<u8> {
        let n = self.feats.len() / 2;
        let mut cols: Vec<Vec<f32>> = (0..FEATURES)
            .map(|f| (0..n).map(|i| (self.feats[2 * i][f] + self.feats[2 * i + 1][f]) * 0.5).collect())
            .collect();
        cols.push((0..n).map(|i| self.flux[2 * i].max(self.flux[2 * i + 1])).collect());
        let mut out = vec![ALGORITHM];
        out.extend_from_slice(&(self.fps * 0.5).to_le_bytes());
        out.extend_from_slice(&(self.t0 + 0.5 / self.fps).to_le_bytes());
        out.push(self.mono as u8);
        out.extend_from_slice(&(n as u32).to_le_bytes());
        let ranges: Vec<(f32, f32)> = cols
            .iter()
            .map(|c| {
                let mut v: Vec<f32> = c.iter().cloned().filter(|x| x.is_finite()).collect();
                if v.is_empty() {
                    return (0.0, 1.0);
                }
                v.sort_by(|a, b| a.total_cmp(b));
                let (lo, hi) = (v[v.len() / 200], v[v.len() - 1 - v.len() / 200]);
                (lo, if hi > lo { hi } else { lo + 1e-6 })
            })
            .collect();
        for (lo, hi) in &ranges {
            out.extend_from_slice(&lo.to_le_bytes());
            out.extend_from_slice(&hi.to_le_bytes());
        }
        for (c, (lo, hi)) in cols.iter().zip(&ranges) {
            for x in c {
                out.push((((x - lo) / (hi - lo)).clamp(0.0, 1.0) * 255.0).round() as u8);
            }
        }
        out
    }

    pub fn from_compact(b: &[u8]) -> Option<VocalTrack> {
        if *b.first()? != ALGORITHM {
            return None;
        }
        let f = |at: usize| b.get(at..at + 4).and_then(|x| x.try_into().ok()).map(f32::from_le_bytes);
        let fps = f(1)?;
        let t0 = f(5)?;
        let mono = *b.get(9)? != 0;
        let n = u32::from_le_bytes(b.get(10..14)?.try_into().ok()?) as usize;
        let mut ranges = Vec::new();
        for c in 0..=FEATURES {
            ranges.push((f(14 + c * 8)?, f(18 + c * 8)?));
        }
        let base = 14 + (FEATURES + 1) * 8;
        if n < 16 || b.len() != base + n * (FEATURES + 1) || !(fps.is_finite() && fps > 0.0 && t0.is_finite()) {
            return None;
        }
        let body = b.get(base..base + n * (FEATURES + 1))?;
        let value = |c: usize, i: usize| ranges[c].0 + body[c * n + i] as f32 / 255.0 * (ranges[c].1 - ranges[c].0);
        let feats = (0..n).map(|i| std::array::from_fn(|c| value(c, i))).collect();
        let flux: Vec<f32> = (0..n).map(|i| value(FEATURES, i)).collect();
        Some(VocalTrack { fps, t0, mono, feats, onsets: Vec::new(), flux, cands: Vec::new() }.with_onsets(ONSET_DELTA, MIN_ONSET_GAP_S))
    }

    pub fn from_bytes(b: &[u8]) -> Option<VocalTrack> {
        let fps = f32::from_le_bytes(b.get(0..4)?.try_into().ok()?);
        let t0 = f32::from_le_bytes(b.get(4..8)?.try_into().ok()?);
        let mono = *b.get(8)? != 0;
        let n = u32::from_le_bytes(b.get(9..13)?.try_into().ok()?) as usize;
        if b.len() != 13 + n.checked_mul(4 * (1 + ONSET_CANDIDATES + FEATURES))? {
            return None;
        }
        let f = |at: usize| b.get(at..at + 4).and_then(|x| x.try_into().ok()).map(f32::from_le_bytes);
        let mut at = 13;
        let mut tracks: Vec<Vec<f32>> = (0..=ONSET_CANDIDATES).map(|_| Vec::with_capacity(n)).collect();
        for track in tracks.iter_mut() {
            for _ in 0..n {
                track.push(f(at)?);
                at += 4;
            }
        }
        let flux = tracks.remove(0);
        let cands = tracks;
        let mut feats = Vec::with_capacity(n);
        for _ in 0..n {
            let mut row = [0.0f32; FEATURES];
            for x in row.iter_mut() {
                *x = f(at)?;
                at += 4;
            }
            feats.push(row);
        }
        Some(VocalTrack { fps, t0, mono, feats, onsets: Vec::new(), flux, cands }.with_onsets(ONSET_DELTA, MIN_ONSET_GAP_S))
    }
}

struct Decimator {
    factor: usize,
    taps: Vec<f32>,
    left: Vec<f32>,
    right: Vec<f32>,
}

impl Decimator {
    fn new(factor: usize) -> Decimator {
        let len = 16 * factor + 1;
        let cutoff = 0.45 / factor as f32;
        let mid = (len - 1) as f32 / 2.0;
        let mut taps: Vec<f32> = (0..len)
            .map(|n| {
                let x = n as f32 - mid;
                let sinc = if x == 0.0 { 2.0 * cutoff } else { (std::f32::consts::TAU * cutoff * x).sin() / (std::f32::consts::PI * x) };
                let hann = 0.5 - 0.5 * (std::f32::consts::TAU * n as f32 / (len - 1) as f32).cos();
                sinc * hann
            })
            .collect();
        let sum: f32 = taps.iter().sum();
        taps.iter_mut().for_each(|t| *t /= sum);
        Decimator { factor, taps, left: Vec::new(), right: Vec::new() }
    }

    fn push(&mut self, l: f32, r: f32, out: &mut Vec<(f32, f32)>) {
        if self.factor == 1 {
            out.push((l, r));
            return;
        }
        self.left.push(l);
        self.right.push(r);
        let len = self.taps.len();
        while self.left.len() >= len {
            let (mut a, mut b) = (0.0, 0.0);
            for (k, t) in self.taps.iter().enumerate() {
                a += t * self.left[k];
                b += t * self.right[k];
            }
            out.push((a, b));
            self.left.drain(..self.factor);
            self.right.drain(..self.factor);
        }
    }
}

pub struct TrackBuilder {
    decim: Decimator,
    rate: f32,
    hpss: bool,
    enabled: bool,
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    in_l: Vec<f32>,
    in_r: Vec<f32>,
    spec_l: Vec<Complex<f32>>,
    spec_r: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    ring: VecDeque<Vec<f32>>,
    ring_first: usize,
    sorted: Vec<Vec<f32>>,
    arrived: usize,
    next_v: usize,
    lv_hist: VecDeque<Vec<f32>>,
    sal: Vec<f32>,
    f0: Vec<f32>,
    band: Vec<f32>,
    centre: Vec<f32>,
    venv: Vec<f32>,
    flux: Vec<f32>,
    flux_raw: Vec<f32>,
    lv_raw_hist: VecDeque<Vec<f32>>,
    side_energy: f64,
    mid_energy: f64,
    decimated: Vec<(f32, f32)>,
    k_lo: usize,
    k_hi: usize,
    kf_lo: usize,
    kf_hi: usize,
    grid: Vec<f32>,
}

impl TrackBuilder {
    pub fn new(sample_rate: u32, params: TrackParams) -> TrackBuilder {
        let factor = ((sample_rate as f32 / 22050.0).round() as usize).max(1);
        let rate = sample_rate as f32 / factor as f32;
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(N);
        let window = (0..N).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N as f32).cos()).collect();
        let bin = |hz: f32| ((hz * N as f32 / rate).round() as usize).min(BINS - 1);
        TrackBuilder {
            decim: Decimator::new(factor),
            rate,
            hpss: params.hpss,
            enabled: params.enabled,
            spec_l: fft.make_output_vec(),
            spec_r: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            fft,
            window,
            buf_l: Vec::with_capacity(N),
            buf_r: Vec::with_capacity(N),
            in_l: vec![0.0; N],
            in_r: vec![0.0; N],
            ring: VecDeque::new(),
            ring_first: 0,
            sorted: (0..BINS).map(|_| Vec::with_capacity(MEDIAN_T + 1)).collect(),
            arrived: 0,
            next_v: 0,
            lv_hist: VecDeque::new(),
            sal: Vec::new(),
            f0: Vec::new(),
            band: Vec::new(),
            centre: Vec::new(),
            venv: Vec::new(),
            flux: Vec::new(),
            flux_raw: Vec::new(),
            lv_raw_hist: VecDeque::new(),
            side_energy: 0.0,
            mid_energy: 0.0,
            decimated: Vec::new(),
            k_lo: bin(300.0),
            k_hi: bin(4000.0),
            kf_lo: bin(250.0),
            kf_hi: bin(5500.0),
            grid: vec![0.0; PITCH_CELLS],
        }
    }

    pub fn push(&mut self, left: f32, right: f32) {
        if !self.enabled {
            return;
        }
        let mut out = std::mem::take(&mut self.decimated);
        out.clear();
        self.decim.push(left, right, &mut out);
        for &(l, r) in &out {
            self.buf_l.push(l);
            self.buf_r.push(r);
            if self.buf_l.len() == N {
                self.frame();
                self.buf_l.drain(..HOP);
                self.buf_r.drain(..HOP);
            }
        }
        self.decimated = out;
    }

    fn frame(&mut self) {
        for i in 0..N {
            self.in_l[i] = self.buf_l[i] * self.window[i];
            self.in_r[i] = self.buf_r[i] * self.window[i];
        }
        if self.fft.process_with_scratch(&mut self.in_l, &mut self.spec_l, &mut self.scratch).is_err()
            || self.fft.process_with_scratch(&mut self.in_r, &mut self.spec_r, &mut self.scratch).is_err()
        {
            return;
        }
        let norm = 1.0 / (N as f32 * 0.25);
        let mut xc = vec![0.0f32; BINS];
        let (mut e_band_c, mut e_band_m, mut e_all_m) = (0.0f32, 0.0f32, 0.0f32);
        for k in 0..BINS {
            let (l, r) = (self.spec_l[k], self.spec_r[k]);
            let energy = l.norm_sqr() + r.norm_sqr();
            let cross = 2.0 * (l.re * r.re + l.im * r.im);
            let c = if energy > 1e-12 { (cross / energy).max(0.0) } else { 0.0 };
            let mid = (l + r) * 0.5;
            let side = (l - r) * 0.5;
            let m = mid.norm() * norm;
            xc[k] = m * c.powi(CENTRE_POWER);
            self.side_energy += side.norm_sqr() as f64;
            self.mid_energy += mid.norm_sqr() as f64;
            e_all_m += m * m;
            if k >= self.k_lo && k <= self.k_hi {
                e_band_m += m * m;
                e_band_c += xc[k] * xc[k];
            }
        }
        self.band.push(if e_all_m > 1e-12 { e_band_c / e_all_m } else { 0.0 });
        self.centre.push(if e_band_m > 1e-12 { e_band_c / e_band_m } else { 0.0 });
        let (sal, f0) = self.salience(&xc);
        self.sal.push(sal);
        self.f0.push(f0);

        for k in 0..BINS {
            let col = &mut self.sorted[k];
            let at = col.partition_point(|v| *v < xc[k]);
            col.insert(at, xc[k]);
        }
        self.ring.push_back(xc);
        if self.ring.len() > MEDIAN_T {
            if let Some(old) = self.ring.pop_front() {
                for k in 0..BINS {
                    let col = &mut self.sorted[k];
                    let at = col.partition_point(|v| *v < old[k]);
                    if at < col.len() {
                        col.remove(at);
                    }
                }
            }
            self.ring_first += 1;
        }
        self.arrived += 1;
        let lead = if self.hpss { MEDIAN_T / 2 + 1 } else { 1 };
        while self.arrived >= self.next_v + lead {
            self.process_v(self.next_v);
            self.next_v += 1;
        }
    }

    fn salience(&mut self, xc: &[f32]) -> (f32, f32) {
        let max = xc.iter().cloned().fold(0.0f32, f32::max);
        if max <= 1e-6 {
            return (0.0, f32::NAN);
        }
        self.grid.iter_mut().for_each(|g| *g = 0.0);
        let floor = max * PEAK_FLOOR;
        let mut total = 0.0f32;
        let hz_per_bin = self.rate / N as f32;
        for k in 2..BINS - 1 {
            if xc[k] > floor && xc[k] > xc[k - 1] && xc[k] >= xc[k + 1] {
                let denom = xc[k - 1] - 2.0 * xc[k] + xc[k + 1];
                let delta = if denom.abs() > 1e-12 { (0.5 * (xc[k - 1] - xc[k + 1]) / denom).clamp(-0.5, 0.5) } else { 0.0 };
                let freq = (k as f32 + delta) * hz_per_bin;
                let amp = xc[k];
                total += amp;
                for h in 1..=HARMONICS {
                    let f0 = freq / h as f32;
                    if f0 < PITCH_LOW_HZ {
                        break;
                    }
                    let cell = (1200.0 * (f0 / PITCH_LOW_HZ).log2() / PITCH_CELL_CENTS).round() as i32;
                    if cell >= PITCH_CELLS as i32 + SPREAD_CELLS {
                        continue;
                    }
                    let weight = amp * HARMONIC_DECAY.powi(h as i32 - 1);
                    for d in -SPREAD_CELLS..=SPREAD_CELLS {
                        let c = cell + d;
                        if c >= 0 && (c as usize) < PITCH_CELLS {
                            let w = (std::f32::consts::PI * d as f32 / (2.0 * SPREAD_CELLS as f32)).cos().powi(2);
                            self.grid[c as usize] += weight * w;
                        }
                    }
                }
            }
        }
        let (mut best, mut cell) = (0.0f32, 0usize);
        for (i, g) in self.grid.iter().enumerate() {
            if *g > best {
                best = *g;
                cell = i;
            }
        }
        if total <= 0.0 {
            return (0.0, f32::NAN);
        }
        (best / total, cell as f32 * PITCH_CELL_CENTS)
    }

    fn process_v(&mut self, c: usize) {
        let pos = c - self.ring_first;
        let xc = &self.ring[pos];
        let mut v = vec![0.0f32; BINS];
        if self.hpss {
            let mut window = [0.0f32; MEDIAN_F];
            for k in 0..BINS {
                let lo = k.saturating_sub(MEDIAN_F / 2);
                let hi = (k + MEDIAN_F / 2 + 1).min(BINS);
                let n = hi - lo;
                window[..n].copy_from_slice(&xc[lo..hi]);
                window[..n].select_nth_unstable_by(n / 2, |a, b| a.total_cmp(b));
                let t = window[n / 2];
                let col = &self.sorted[k];
                let s = col[col.len() / 2];
                let x = xc[k];
                let x2 = x * x;
                let (hs, ts) = (1.5 * s, 1.5 * t);
                v[k] = x * x2 / (x2 + hs * hs + ts * ts + 1e-12);
            }
        } else {
            v.copy_from_slice(xc);
        }
        let band: f32 = v[self.k_lo..=self.k_hi].iter().map(|x| x * x).sum();
        self.venv.push(band);
        let lv: Vec<f32> = v.iter().map(|x| (1.0 + FLUX_LOG_GAIN * x).ln()).collect();
        let mut flux = 0.0f32;
        if self.lv_hist.len() >= 2 {
            let old = &self.lv_hist[self.lv_hist.len() - 2];
            for k in self.kf_lo..=self.kf_hi {
                let lo = k.saturating_sub(1);
                let hi = (k + 1).min(BINS - 1);
                let reference = old[lo].max(old[k]).max(old[hi]);
                flux += (lv[k] - reference).max(0.0);
            }
        }
        self.flux.push(flux);
        let lv_raw: Vec<f32> = xc.iter().map(|x| (1.0 + FLUX_LOG_GAIN * x).ln()).collect();
        let mut flux_raw = 0.0f32;
        if self.lv_raw_hist.len() >= 2 {
            let old = &self.lv_raw_hist[self.lv_raw_hist.len() - 2];
            for k in self.kf_lo..=self.kf_hi {
                let lo = k.saturating_sub(1);
                let hi = (k + 1).min(BINS - 1);
                flux_raw += (lv_raw[k] - old[lo].max(old[k]).max(old[hi])).max(0.0);
            }
        }
        self.flux_raw.push(flux_raw);
        self.lv_raw_hist.push_back(lv_raw);
        if self.lv_raw_hist.len() > 3 {
            self.lv_raw_hist.pop_front();
        }
        self.lv_hist.push_back(lv);
        if self.lv_hist.len() > 3 {
            self.lv_hist.pop_front();
        }
    }

    pub fn finish(mut self) -> VocalTrack {
        while self.next_v < self.arrived {
            self.process_v(self.next_v);
            self.next_v += 1;
        }
        let frames = self.arrived;
        if frames < 8 {
            return VocalTrack::default();
        }
        let fps = self.rate / HOP as f32;
        let mono = self.mid_energy > 0.0 && self.side_energy / self.mid_energy < 1e-3;
        let fluct = fluctuation(&self.f0, &self.sal);
        let modulation = modulation(&self.venv, fps);
        let feats = (0..frames).map(|t| [self.sal[t], fluct[t], modulation[t], self.band[t], self.centre[t]]).collect();
        let t0 = (N / 2) as f32 / self.rate;
        let cands = vec![self.flux, self.flux_raw, envelope_flux(&self.venv), salience_rise(&self.sal), pitch_change(&self.f0)];
        let flux = mix_candidates(&cands, &ONSET_MIX);
        let onsets = pick_onsets(&flux, fps, t0, ONSET_DELTA, MIN_ONSET_GAP_S);
        VocalTrack { fps, t0, mono, feats, onsets, flux, cands }
    }
}

fn median_of(v: &[f32]) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let mut s: Vec<f32> = v.iter().cloned().filter(|x| x.is_finite()).collect();
    if s.is_empty() {
        return 0.0;
    }
    s.sort_by(|a, b| a.total_cmp(b));
    s[s.len() / 2]
}

pub fn iqr_of(v: &[f32]) -> f32 {
    let mut s: Vec<f32> = v.iter().cloned().filter(|x| x.is_finite()).collect();
    if s.len() < 4 {
        return 1.0;
    }
    s.sort_by(|a, b| a.total_cmp(b));
    (s[s.len() * 3 / 4] - s[s.len() / 4]).max(1e-9)
}

fn fluctuation(f0: &[f32], sal: &[f32]) -> Vec<f32> {
    let n = f0.len();
    let voiced_floor = median_of(sal);
    let trend: Vec<f32> = (0..n)
        .map(|t| {
            let lo = t.saturating_sub(5);
            let hi = (t + 6).min(n);
            let vals: Vec<f32> = f0[lo..hi].iter().cloned().filter(|x| x.is_finite()).collect();
            median_of(&vals)
        })
        .collect();
    let dev: Vec<f32> = (0..n).map(|t| if f0[t].is_finite() && sal[t] >= voiced_floor && (f0[t] - trend[t]).abs() <= 150.0 { f0[t] - trend[t] } else { f32::NAN }).collect();
    (0..n)
        .map(|t| {
            let lo = t.saturating_sub(13);
            let hi = (t + 14).min(n);
            let (mut sum, mut count) = (0.0f32, 0usize);
            for d in &dev[lo..hi] {
                if d.is_finite() {
                    sum += d * d;
                    count += 1;
                }
            }
            if count < 6 {
                return 0.0;
            }
            let sigma = (sum / count as f32).sqrt();
            ((sigma - 8.0) / 40.0).clamp(0.0, 1.0)
        })
        .collect()
}

fn modulation(venv: &[f32], fps: f32) -> Vec<f32> {
    let n = venv.len();
    let alpha = |hz: f32| 1.0 - (-std::f32::consts::TAU * hz / fps).exp();
    let (a8, a2, a05) = (alpha(8.0), alpha(2.0), alpha(0.5));
    let (mut y8, mut y2, mut y05) = (0.0f32, 0.0f32, 0.0f32);
    let mut band = vec![0.0f32; n];
    let mut dev = vec![0.0f32; n];
    for t in 0..n {
        let x = (venv[t] + 1e-9).ln();
        if t == 0 {
            y8 = x;
            y2 = x;
            y05 = x;
        }
        y8 += a8 * (x - y8);
        y2 += a2 * (x - y2);
        y05 += a05 * (x - y05);
        band[t] = y8 - y2;
        dev[t] = x - y05;
    }
    let half = (fps * 0.25) as usize;
    let mut prefix_b = vec![0.0f64; n + 1];
    let mut prefix_d = vec![0.0f64; n + 1];
    for t in 0..n {
        prefix_b[t + 1] = prefix_b[t] + (band[t] * band[t]) as f64;
        prefix_d[t + 1] = prefix_d[t] + (dev[t] * dev[t]) as f64;
    }
    (0..n)
        .map(|t| {
            let (lo, hi) = (t.saturating_sub(half), (t + half + 1).min(n));
            let b = (prefix_b[hi] - prefix_b[lo]) / (hi - lo) as f64;
            let d = (prefix_d[hi] - prefix_d[lo]) / (hi - lo) as f64;
            (b.sqrt() / (d.sqrt() + 1e-6)) as f32
        })
        .collect()
}

pub fn salience_rise(sal: &[f32]) -> Vec<f32> {
    let n = sal.len();
    let mean = |a: usize, b: usize| if b > a { sal[a..b].iter().sum::<f32>() / (b - a) as f32 } else { 0.0 };
    (0..n).map(|t| (mean((t + 1).min(n), (t + 6).min(n)) - mean(t.saturating_sub(5), t)).max(0.0)).collect()
}

fn pitch_change(f0: &[f32]) -> Vec<f32> {
    let n = f0.len();
    let med = |a: usize, b: usize| {
        let v: Vec<f32> = f0[a..b.min(n)].iter().cloned().filter(|x| x.is_finite()).collect();
        (v.len() >= 2).then(|| median_of(&v))
    };
    (0..n)
        .map(|t| match (med(t.saturating_sub(5), t), med((t + 1).min(n), (t + 6).min(n))) {
            (Some(a), Some(b)) => ((b - a).abs() / 100.0).min(12.0),
            _ => 0.0,
        })
        .collect()
}

pub fn mix_candidates(cands: &[Vec<f32>], weights: &[f32]) -> Vec<f32> {
    let n = cands.first().map_or(0, |c| c.len());
    let mut out = vec![0.0f32; n];
    for (c, w) in cands.iter().zip(weights) {
        if *w <= 0.0 || c.len() != n {
            continue;
        }
        let mut sorted: Vec<f32> = c.iter().cloned().filter(|x| x.is_finite()).collect();
        if sorted.is_empty() {
            continue;
        }
        sorted.sort_by(|a, b| a.total_cmp(b));
        let med = sorted[sorted.len() / 2];
        let iqr = iqr_of(c);
        for (o, x) in out.iter_mut().zip(c) {
            *o += w * ((x - med) / iqr).max(0.0);
        }
    }
    out
}

fn envelope_flux(venv: &[f32]) -> Vec<f32> {
    let l: Vec<f32> = venv.iter().map(|v| (v + 1e-9).ln()).collect();
    let smooth: Vec<f32> = (0..l.len()).map(|t| (l[t.saturating_sub(1)] + l[t] + l[(t + 1).min(l.len() - 1)]) / 3.0).collect();
    (0..l.len()).map(|t| if t >= 3 { (smooth[t] - smooth[t - 3]).max(0.0) } else { 0.0 }).collect()
}

pub fn pick_onsets(flux: &[f32], fps: f32, t0: f32, delta: f32, gap_s: f32) -> Vec<(f32, f32)> {
    let n = flux.len();
    let iqr = iqr_of(flux);
    let half = (fps * 0.25) as usize;
    let gap = (gap_s * fps).ceil() as usize;
    let mut picked: Vec<(usize, f32)> = Vec::new();
    for t in 3..n.saturating_sub(3) {
        let lo = t.saturating_sub(half);
        let hi = (t + half + 1).min(n);
        let local = median_of(&flux[lo..hi]);
        let threshold = local + delta * iqr;
        let is_peak = (t.saturating_sub(3)..=(t + 3).min(n - 1)).all(|u| flux[u] <= flux[t]);
        if is_peak && flux[t] > threshold {
            let strength = (flux[t] - threshold) / iqr;
            match picked.last_mut() {
                Some(last) if t - last.0 < gap => {
                    if strength > last.1 {
                        *last = (t, strength);
                    }
                }
                _ => picked.push((t, strength)),
            }
        }
    }
    picked.into_iter().map(|(t, s)| (t0 + t as f32 / fps, s)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build(rate: u32, seconds: f32, mut sample: impl FnMut(usize) -> (f32, f32)) -> VocalTrack {
        let mut b = TrackBuilder::new(rate, TrackParams::default());
        for i in 0..(seconds * rate as f32) as usize {
            let (l, r) = sample(i);
            b.push(l, r);
        }
        b.finish()
    }

    fn tone(rate: u32, hz: f32, i: usize, a: f32) -> f32 {
        (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin() * a
    }

    #[test]
    fn the_track_has_about_86_frames_per_second_at_44_khz() {
        let t = build(44100, 5.0, |i| (tone(44100, 440.0, i, 0.3), tone(44100, 440.0, i, 0.3)));
        assert!((t.fps - 86.13).abs() < 0.1, "{}", t.fps);
        assert!(t.feats.len() > 5 * 80 && t.feats.len() < 5 * 90, "{}", t.feats.len());
        assert!(t.mono);
    }

    #[test]
    fn a_harmonic_tone_has_more_salience_than_noise() {
        let harmonic = build(44100, 4.0, |i| {
            let s: f32 = (1..=5).map(|h| tone(44100, 220.0 * h as f32, i, 0.1 / h as f32)).sum();
            (s, s)
        });
        let noise = build(44100, 4.0, |i| {
            let x = (i as u32).wrapping_mul(2654435761).rotate_left(13) ^ 0x9E3779B9;
            let v = ((x % 2000) as f32 / 1000.0 - 1.0) * 0.1;
            (v, v)
        });
        let mean = |t: &VocalTrack| t.feats.iter().map(|f| f[0]).sum::<f32>() / t.feats.len() as f32;
        assert!(mean(&harmonic) > 2.0 * mean(&noise), "{} {}", mean(&harmonic), mean(&noise));
    }

    #[test]
    fn a_wide_panned_tone_has_a_lower_centre_ratio_than_a_centred_one() {
        let centred = build(44100, 3.0, |i| (tone(44100, 800.0, i, 0.3), tone(44100, 800.0, i, 0.3)));
        let wide = build(44100, 3.0, |i| (tone(44100, 800.0, i, 0.3), -tone(44100, 800.0, i, 0.3)));
        let mean = |t: &VocalTrack| t.feats.iter().map(|f| f[4]).sum::<f32>() / t.feats.len() as f32;
        assert!(mean(&centred) > 5.0 * mean(&wide).max(1e-6), "{} {}", mean(&centred), mean(&wide));
        assert!(!wide.mono);
    }

    #[test]
    fn onsets_are_found_where_a_note_starts() {
        let t = build(44100, 6.0, |i| {
            let s = i as f32 / 44100.0;
            let on = (1.0..2.0).contains(&s) || (3.0..4.0).contains(&s);
            let v = if on { tone(44100, 900.0, i, 0.3) } else { 0.0 };
            (v, v)
        });
        let near = |at: f32| t.onsets.iter().any(|(s, _)| (s - at).abs() < 0.12);
        assert!(near(1.0) && near(3.0), "{:?}", t.onsets);
    }

    #[test]
    fn a_track_survives_the_compact_form_closely() {
        let t = build(44100, 8.0, |i| {
            let s: f32 = (1..=4).map(|h| tone(44100, 300.0 * h as f32, i, 0.1)).sum();
            let on = (i / 44100) % 2 == 0;
            let v = if on { s } else { 0.0 };
            (v, v)
        });
        let c = t.to_compact();
        assert!(c.len() < 12 * t.feats.len(), "{} bytes", c.len());
        let back = VocalTrack::from_compact(&c).unwrap();
        assert_eq!(back.feats.len(), t.feats.len() / 2);
        assert!((back.fps * 2.0 - t.fps).abs() < 1e-3);
        let (a, b) = (back.feats[100][3], (t.feats[200][3] + t.feats[201][3]) * 0.5);
        assert!((a - b).abs() < 0.02 * b.abs().max(0.1), "{a} {b}");
        assert!(VocalTrack::from_compact(&c[..20]).is_none());
        assert!(VocalTrack::from_compact(&[]).is_none());
    }

    #[test]
    fn other_sample_rates_and_tiny_inputs_work() {
        assert!(build(48000, 3.0, |i| (tone(48000, 500.0, i, 0.2), tone(48000, 500.0, i, 0.2))).feats.len() > 200);
        assert!(build(22050, 3.0, |i| (tone(22050, 500.0, i, 0.2), tone(22050, 500.0, i, 0.2))).feats.len() > 200);
        assert!(build(96000, 3.0, |i| (tone(96000, 500.0, i, 0.2), tone(96000, 500.0, i, 0.2))).feats.len() > 200);
        assert!(build(44100, 0.05, |_| (0.1, 0.1)).feats.is_empty());
        assert!(build(44100, 3.0, |_| (0.0, 0.0)).feats.iter().all(|f| f.iter().all(|x| x.is_finite())));
    }
}
