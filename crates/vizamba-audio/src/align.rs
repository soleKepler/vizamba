#![allow(clippy::needless_range_loop)]

use crate::syllables;
use crate::track::{iqr_of, VocalTrack, FEATURES};

#[derive(Debug, Clone)]
pub struct Params {
    pub weights: [f32; FEATURES],
    pub syllable_s: f32,
    pub hold: f32,
    pub min_confidence: f32,
    pub calibrate: bool,
    pub use_onsets: bool,
    pub energy_weight: f64,
    pub start_sigma: f64,
    pub length_weight: f64,
    pub virtual_cost: f64,
    pub skip_cost: f64,
    pub match_sigma: f64,
    pub strength_weight: f64,
}

impl Default for Params {
    fn default() -> Self {
        Params { weights: [0.0, 0.0, 1.0, 0.4, 0.0], syllable_s: 0.26, hold: 2.0, min_confidence: 0.2, calibrate: true, use_onsets: true, energy_weight: 5.0, start_sigma: 0.2, length_weight: 1.5, virtual_cost: 0.5, skip_cost: 0.1, match_sigma: 0.5, strength_weight: 1.0 }
    }
}

#[derive(Debug, Clone)]
pub struct LineIn {
    pub start_ms: f64,
    pub text: String,
}

#[derive(Debug, Clone, Default)]
pub struct LineOut {
    pub span: (f64, f64),
    pub syllables: Vec<(f64, usize)>,
    pub confidence: f32,
    pub weak: bool,
}

pub struct Scores {
    pub p: Vec<f32>,
    pub fps: f32,
}

fn median(v: &mut [f32]) -> f32 {
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

pub fn scores(track: &VocalTrack, lines: &[LineIn], turkish: bool, params: &Params) -> Scores {
    let n = track.feats.len();
    let fps = track.fps;
    let mut z: Vec<[f32; FEATURES]> = vec![[0.0; FEATURES]; n];
    for f in 0..FEATURES {
        let col: Vec<f32> = track.feats.iter().map(|x| x[f]).collect();
        let mut sorted = col.clone();
        let m = median(&mut sorted);
        let iqr = iqr_of(&col);
        for t in 0..n {
            z[t][f] = ((col[t] - m) / iqr).clamp(-6.0, 6.0);
        }
    }
    let mut weights = params.weights;
    let mut bias = 0.0f32;
    if params.calibrate {
        if let Some((w, b)) = calibrate(&z, lines, fps, track.t0, turkish, params) {
            weights = w;
            bias = b;
        }
    }
    let raw: Vec<f32> = z.iter().map(|row| 1.0 / (1.0 + (-(row.iter().zip(&weights).map(|(a, b)| a * b).sum::<f32>() - bias)).exp())).collect();
    let half = 4;
    let p = (0..n)
        .map(|t| {
            let mut w: Vec<f32> = raw[t.saturating_sub(half)..(t + half + 1).min(n)].to_vec();
            median(&mut w)
        })
        .collect();
    Scores { p, fps }
}

type Ranges = Vec<(usize, usize)>;

fn label_ranges(n: usize, lines: &[LineIn], fps: f32, track_t0: f32, turkish: bool, params: &Params) -> (Ranges, Ranges) {
    let t0f = track_t0 as f64;
    let at = |s: f64| (((s - t0f) * fps as f64) as isize).clamp(0, n as isize) as usize;
    let mut pos: Ranges = Vec::new();
    let mut neg: Ranges = Vec::new();
    if let Some(first) = lines.first() {
        neg.push((0, at(first.start_ms / 1000.0 - 1.0)));
    }
    for (i, line) in lines.iter().enumerate() {
        let t0 = line.start_ms / 1000.0;
        let next = lines[i + 1..].iter().map(|l| l.start_ms / 1000.0).find(|s| *s > t0);
        let blank = !line.text.chars().any(|c| c.is_alphanumeric());
        if blank {
            if let Some(e) = next {
                neg.push((at(t0), at(e)));
            }
            continue;
        }
        let d = syllables::syllable_starts(&line.text, turkish).len().max(1) as f64 * params.syllable_s as f64;
        pos.push((at(t0 + 0.2), at(t0 + (0.6 * d).clamp(0.25, 1.0))));
        if let Some(e) = next {
            let from = t0 + 2.5 * d + 1.0;
            if e - 1.0 > from {
                neg.push((at(from), at(e - 1.0)));
            }
        }
    }
    (pos, neg)
}

fn calibrate(z: &[[f32; FEATURES]], lines: &[LineIn], fps: f32, track_t0: f32, turkish: bool, params: &Params) -> Option<([f32; FEATURES], f32)> {
    let (pos, neg) = label_ranges(z.len(), lines, fps, track_t0, turkish, params);
    let frames = |ranges: &[(usize, usize)]| ranges.iter().map(|(a, b)| b.saturating_sub(*a)).sum::<usize>();
    let min_frames = (3.0 * fps) as usize;
    if frames(&pos) < min_frames || frames(&neg) < min_frames {
        return None;
    }
    let mut w = params.weights;
    let mut bias = 0.0f32;
    for f in 0..FEATURES {
        let stats = |ranges: &[(usize, usize)]| {
            let (mut sum, mut sq, mut c) = (0.0f64, 0.0f64, 0usize);
            for &(a, b) in ranges {
                for row in &z[a..b] {
                    sum += row[f] as f64;
                    sq += (row[f] * row[f]) as f64;
                    c += 1;
                }
            }
            let mean = sum / c.max(1) as f64;
            (mean, (sq / c.max(1) as f64 - mean * mean).max(1e-6))
        };
        let (mp, vp) = stats(&pos);
        let (mn, vn) = stats(&neg);
        let pooled = ((vp + vn) / 2.0).sqrt();
        let d = ((mp - mn) / pooled).max(0.0) as f32;
        w[f] = 0.5 * params.weights[f] + 0.5 * d;
        bias += w[f] * ((mp + mn) / 2.0) as f32;
    }
    Some((w, bias))
}

pub fn align(track: &VocalTrack, lines: &[LineIn], turkish: bool, params: &Params) -> Vec<LineOut> {
    align_full(track, lines, turkish, params).0
}

pub fn align_full(track: &VocalTrack, lines: &[LineIn], turkish: bool, params: &Params) -> (Vec<LineOut>, Scores) {
    if track.feats.len() < 16 || track.fps <= 0.0 {
        return (vec![LineOut { weak: true, ..Default::default() }; lines.len()], Scores { p: Vec::new(), fps: 0.0 });
    }
    let sc = scores(track, lines, turkish, params);
    let n = sc.p.len();
    let fps = sc.fps as f64;
    let t0 = track.t0 as f64;
    let mut prefix = vec![0.0f64; n + 1];
    for t in 0..n {
        prefix[t + 1] = prefix[t] + (sc.p[t] - 0.5) as f64;
    }
    let mut prefix_p = vec![0.0f64; n + 1];
    for t in 0..n {
        prefix_p[t + 1] = prefix_p[t] + sc.p[t] as f64;
    }
    let onsets: Vec<(f64, f32)> = track
        .onsets
        .iter()
        .filter(|(t, _)| {
            let i = ((((*t as f64) - t0).max(0.0) * fps) as usize).min(n - 1);
            sc.p[i] > 0.4
        })
        .map(|(t, s)| (*t as f64, *s))
        .collect();
    let out: Vec<LineOut> = lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let t0 = line.start_ms / 1000.0;
            let next = lines[i + 1..].iter().map(|l| l.start_ms / 1000.0).find(|s| *s > t0);
            align_line(&line.text, t0, next, turkish, params, &prefix, &prefix_p, &onsets, fps, track.t0 as f64, n)
        })
        .collect();
    (out, sc)
}

#[allow(clippy::too_many_arguments)]
fn align_line(text: &str, t0: f64, next: Option<f64>, turkish: bool, params: &Params, prefix: &[f64], prefix_p: &[f64], onsets: &[(f64, f32)], fps: f64, track_t0: f64, n: usize) -> LineOut {
    let starts = syllables::syllable_starts(text, turkish);
    if starts.is_empty() {
        return LineOut { span: (t0 * 1000.0, t0 * 1000.0), weak: true, ..Default::default() };
    }
    let k = starts.len();
    let d = k as f64 * params.syllable_s as f64;
    let frame = |s: f64| (((s - track_t0) * fps).round() as isize).clamp(0, n as isize) as usize;
    let step = 2.0 / fps;
    let near_onset = |s: f64| onsets.iter().any(|(t, _)| (t - s).abs() < 0.05);
    let mut best = (f64::INFINITY, t0, t0 + d);
    let mut all: Vec<(f64, f64, f64)> = Vec::new();
    let mut s = t0 - 0.35;
    while s <= t0 + 0.6 {
        let e_min = s + 0.5 * d;
        let e_cap = (s + 2.5 * d).min(next.map_or(f64::INFINITY, |x| x + 0.2));
        let mut e = e_min;
        let e_max = e_cap.max(e_min + 0.2);
        while e <= e_max {
            let (a, b) = (frame(s), frame(e));
            let energy = prefix[b] - prefix[a];
            let length = (e - s) / d;
            let shift = (s - t0) / params.start_sigma;
            let cost = -params.energy_weight * energy / fps + params.length_weight * length.ln().powi(2) + 0.5 * shift * shift - if near_onset(s) { 0.5 } else { 0.0 };
            all.push((cost, s, e));
            if cost < best.0 {
                best = (cost, s, e);
            }
            e += step;
        }
        s += step;
    }
    let (cost, s, e) = best;
    let runner = all.iter().filter(|(_, ss, ee)| (ss - s).abs() > 0.3 || (ee - e).abs() > 0.5).map(|x| x.0).fold(f64::INFINITY, f64::min);
    let margin = if runner.is_finite() { (runner - cost).max(0.0) } else { 4.0 };
    let a = frame(s).min(n.saturating_sub(1));
    let b = frame(e).max(a + 1).min(n);
    let mean_p = (prefix_p[b] - prefix_p[a]) / (b - a) as f64;

    let (times, matched) = word_times(&starts, s, e, onsets, params);
    let anchored = (matched as f64 / k as f64).sqrt();
    let confidence = (anchored * mean_p * (1.0 - (-margin / 2.0).exp())) as f32;
    let even = confidence < params.min_confidence || !params.use_onsets;
    let syllables: Vec<(f64, usize)> = if even {
        starts.iter().enumerate().map(|(i, c)| ((s + (e - s) * i as f64 / k as f64) * 1000.0, *c)).collect()
    } else {
        times.iter().zip(&starts).map(|(t, c)| (t * 1000.0, *c)).collect()
    };
    LineOut { span: (s * 1000.0, e * 1000.0), syllables, confidence, weak: mean_p < 0.4 }
}

fn word_times(starts: &[usize], s: f64, e: f64, onsets: &[(f64, f32)], params: &Params) -> (Vec<f64>, usize) {
    let k = starts.len();
    let dh = (e - s) / (k as f64 + params.hold as f64);
    let cands: Vec<(f64, f32)> = onsets.iter().filter(|(t, _)| *t > s + 0.08 && *t < e).cloned().collect();
    let j = cands.len();
    let items = k.saturating_sub(1);
    if items == 0 || j == 0 {
        return ((0..k).map(|i| s + dh * i as f64).collect(), 1);
    }
    let (virt_cost, skip_cost) = (params.virtual_cost, params.skip_cost);
    let mut f = vec![vec![0.0f64; j + 1]; items + 1];
    let mut from = vec![vec![0u8; j + 1]; items + 1];
    for b in 1..=j {
        f[0][b] = b as f64 * skip_cost;
        from[0][b] = 2;
    }
    for a in 1..=items {
        f[a][0] = a as f64 * virt_cost;
        from[a][0] = 1;
        for b in 1..=j {
            let expect = s + dh * a as f64;
            let dt = (cands[b - 1].0 - expect) / (params.match_sigma * dh);
            let strength = (cands[b - 1].1 as f64).min(3.0) / 3.0;
            let matched = f[a - 1][b - 1] + dt * dt - params.strength_weight * strength;
            let virt = f[a - 1][b] + virt_cost;
            let skip = f[a][b - 1] + skip_cost;
            let (mut v, mut w) = (matched, 0u8);
            if virt < v {
                v = virt;
                w = 1;
            }
            if skip < v {
                v = skip;
                w = 2;
            }
            f[a][b] = v;
            from[a][b] = w;
        }
    }
    let mut assigned: Vec<Option<f64>> = vec![None; k];
    assigned[0] = Some(s);
    let (mut a, mut b) = (items, j);
    while a > 0 || b > 0 {
        if a == 0 {
            break;
        }
        if b == 0 {
            a -= 1;
            continue;
        }
        match from[a][b] {
            0 => {
                assigned[a] = Some(cands[b - 1].0);
                a -= 1;
                b -= 1;
            }
            1 => a -= 1,
            _ => b -= 1,
        }
    }
    let matched = assigned.iter().filter(|x| x.is_some()).count();
    let mut out = vec![0.0f64; k];
    let mut last = 0usize;
    for i in 1..k {
        if assigned[i].is_some() {
            let (t0, t1) = (assigned[last].unwrap_or(s), assigned[i].unwrap_or(e));
            for m in last + 1..i {
                out[m] = t0 + (t1 - t0) * (m - last) as f64 / (i - last) as f64;
            }
            out[i] = t1;
            last = i;
        }
    }
    out[0] = s;
    let t_last = assigned[last].unwrap_or(s);
    let tail = k - 1 - last;
    for m in last + 1..k {
        out[m] = t_last + (e - t_last) * (m - last) as f64 / (tail as f64 + params.hold as f64);
    }
    (out, matched)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat_track(seconds: f32, sung: &[(f32, f32)]) -> VocalTrack {
        let fps = 86.0;
        let n = (seconds * fps) as usize;
        let feats = (0..n)
            .map(|t| {
                let s = t as f32 / fps;
                let on = sung.iter().any(|(a, b)| s >= *a && s < *b);
                let noise = ((t * 7919) % 100) as f32 / 1000.0;
                let mut row = [0.0f32; FEATURES];
                row[..5].copy_from_slice(&if on { [0.8 + noise, 0.6, 0.5, 0.6, 0.9] } else { [0.1 + noise, 0.0, 0.1, 0.2, 0.2] });
                row
            })
            .collect();
        VocalTrack { fps, t0: 0.0, mono: false, feats, onsets: Vec::new(), flux: Vec::new(), cands: Vec::new() }
    }

    #[test]
    fn the_line_span_follows_the_singing_and_ends_before_the_instrumental() {
        let track = flat_track(40.0, &[(2.0, 4.5), (6.0, 8.5), (20.0, 23.0)]);
        let lines = vec![
            LineIn { start_ms: 2000.0, text: "hello world again".into() },
            LineIn { start_ms: 6000.0, text: "hello world again".into() },
            LineIn { start_ms: 20000.0, text: "hello world again here".into() },
        ];
        let out = align(&track, &lines, false, &Params::default());
        assert!((out[0].span.0 - 2000.0).abs() < 300.0 && (out[0].span.1 - 4500.0).abs() < 600.0, "{:?}", out[0].span);
        assert!(out[1].span.1 < 9500.0, "{:?}", out[1].span);
        assert!((out[2].span.0 - 20000.0).abs() < 300.0, "{:?}", out[2].span);
        assert!(out.iter().all(|l| !l.syllables.is_empty()));
    }

    #[test]
    fn words_snap_to_onsets_when_they_fit_and_spread_evenly_otherwise() {
        let params = Params::default();
        let starts = vec![0, 3, 6, 9];
        let onsets = vec![(1.5, 2.0f32), (2.2, 2.0), (3.1, 2.0)];
        let (t, matched) = word_times(&starts, 1.0, 4.0, &onsets, &params);
        assert_eq!(t.len(), 4);
        assert_eq!(t[0], 1.0);
        assert!(matched >= 3);
        assert!(t.windows(2).all(|w| w[1] > w[0]), "{t:?}");
        let (even, matched) = word_times(&starts, 1.0, 4.0, &[], &params);
        assert_eq!(matched, 1);
        assert!(even.windows(2).all(|w| w[1] > w[0]));
    }

    #[test]
    fn random_tracks_and_lyrics_never_panic_or_give_odd_spans() {
        let mut state = 0x9E3779B97F4A7C15u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1u64 << 53) as f64
        };
        let words = ["la", "hello", "world", "さよなら", "güneşin", "a", "", "...", "beautiful", "x y z"];
        for _ in 0..300 {
            let n = [0usize, 1, 15, 16, 17, 100, 500, 2000][(next() * 8.0) as usize % 8];
            let fps = 10.0 + next() as f32 * 150.0;
            let t0 = (next() as f32 - 0.2) * 0.1;
            let feats = (0..n).map(|_| std::array::from_fn(|_| next() as f32 * 2.0 - 0.5)).collect();
            let onsets = (0..n / 8).map(|_| (next() as f32 * n as f32 / fps, next() as f32 * 4.0)).collect();
            let track = VocalTrack { fps, t0, mono: next() > 0.5, feats, onsets, flux: Vec::new(), cands: Vec::new() };
            let count = (next() * 30.0) as usize;
            let lines: Vec<LineIn> = (0..count)
                .map(|_| {
                    let text = (0..(next() * 6.0) as usize).map(|_| words[(next() * words.len() as f64) as usize % words.len()]).collect::<Vec<_>>().join(" ");
                    LineIn { start_ms: (next() * (n as f64 / fps as f64 + 20.0) * 1000.0 - 2000.0).floor(), text }
                })
                .collect();
            let out = align(&track, &lines, next() > 0.5, &Params::default());
            assert_eq!(out.len(), lines.len());
            for line in &out {
                assert!(line.span.0.is_finite() && line.span.1.is_finite() && line.span.1 >= line.span.0, "{:?}", line.span);
                assert!(line.syllables.iter().all(|s| s.0.is_finite()));
                assert!(line.confidence.is_finite());
            }
        }
    }

    #[test]
    fn lines_at_or_past_the_end_of_the_track_do_not_panic() {
        let track = flat_track(10.0, &[(2.0, 4.0)]);
        let lines = vec![
            LineIn { start_ms: 2000.0, text: "hello world".into() },
            LineIn { start_ms: 9990.0, text: "the end".into() },
            LineIn { start_ms: 10_500.0, text: "past the end".into() },
            LineIn { start_ms: 60_000.0, text: "way past".into() },
            LineIn { start_ms: 60_000.0, text: "same time".into() },
            LineIn { start_ms: 0.0, text: "".into() },
        ];
        let out = align(&track, &lines, false, &Params::default());
        assert_eq!(out.len(), lines.len());
    }

    #[test]
    fn a_track_that_is_too_short_gives_weak_lines() {
        let out = align(&VocalTrack::default(), &[LineIn { start_ms: 0.0, text: "a".into() }], false, &Params::default());
        assert!(out[0].weak);
    }
}
