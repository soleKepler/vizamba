use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::{json, Value};
use vizamba_audio::syllables;

struct Word {
    at_ms: f64,
    at_char: usize,
}

struct Line {
    end: Option<f64>,
    start: f64,
    text: String,
    words: Vec<Word>,
}

struct Song {
    meta: String,
    id: String,
    lines: Vec<Line>,
    path: PathBuf,
}

struct Input {
    start: f64,
    text: String,
}

#[derive(Clone)]
struct Pred {
    words: Vec<f64>,
    end: f64,
}

struct Context<'a> {
    truth: &'a [(f64, f64)],
    track: &'a vizamba_audio::track::VocalTrack,
    inputs: &'a [Input],
    turkish: bool,
    spans: &'a [(u32, u32)],
}

type Method = Box<dyn Fn(&Context) -> Vec<Pred>>;
type PerSong = Vec<(String, Tally, f64)>;

const SYLLABLE_MS: f64 = 220.0;
const CLOSE_LINE_MS: f64 = 8000.0;
const CLOSE_LINE_SHARE: f64 = 0.70;
const SWEEP_MS_PER_CHAR_MAX: f64 = 250.0;
const MIN_VOCAL_MS: f64 = 400.0;
const MIN_VOCAL_MS_PER_CHAR: f64 = 40.0;
const LAST_LINE_MS: f64 = 4000.0;

fn window_end(ctx: &Context, i: usize) -> f64 {
    let start = ctx.inputs[i].start;
    let est = estimate(ctx, i);
    ctx.inputs[i + 1..].iter().map(|l| l.start).find(|s| *s > start).unwrap_or(start + (est * 2.0).max(LAST_LINE_MS))
}

fn estimate(ctx: &Context, i: usize) -> f64 {
    syllables::syllable_starts(&ctx.inputs[i].text, ctx.turkish).len().max(1) as f64 * SYLLABLE_MS
}

fn chars_of(text: &str) -> f64 {
    text.chars().count().max(1) as f64
}

fn b0(ctx: &Context) -> Vec<Pred> {
    even_over(ctx, |_| None)
}

fn even_over(ctx: &Context, vocal: impl Fn(usize) -> Option<(f64, Vec<(f64, f64)>)>) -> Vec<Pred> {
    (0..ctx.inputs.len())
        .map(|i| {
            let line = &ctx.inputs[i];
            let start = line.start;
            let end = window_end(ctx, i);
            let n = chars_of(&line.text);
            let window = (end - start).max(1.0);
            if let Some((sing, spans)) = vocal(i) {
                let at = |frac: f64| {
                    let mut need = sing * frac;
                    for (a, b) in &spans {
                        if need <= b - a {
                            return a + need;
                        }
                        need -= b - a;
                    }
                    spans.last().map_or(start, |s| s.1)
                };
                return Pred { words: (0..=line.text.chars().count()).map(|c| at(c as f64 / n)).collect(), end: at(1.0) };
            }
            let mut sing = estimate(ctx, i);
            if window <= CLOSE_LINE_MS {
                sing = sing.max(window * CLOSE_LINE_SHARE);
            }
            let sing = sing.min(window);
            Pred { words: (0..=line.text.chars().count()).map(|c| start + sing * c as f64 / n).collect(), end: start + sing }
        })
        .collect()
}

fn b1(ctx: &Context) -> Vec<Pred> {
    let base = b0(ctx);
    let spans = even_over(ctx, |i| {
        let line = &ctx.inputs[i];
        let (start, end) = (line.start, window_end(ctx, i));
        let n = chars_of(&line.text);
        let clipped: Vec<(f64, f64)> = ctx
            .spans
            .iter()
            .map(|&(a, b)| ((a as f64).max(start), (b as f64).min(end)))
            .filter(|(a, b)| b > a)
            .collect();
        let active: f64 = clipped.iter().map(|(a, b)| b - a).sum();
        if active < MIN_VOCAL_MS || active < n * MIN_VOCAL_MS_PER_CHAR {
            return None;
        }
        Some((active.min(n * SWEEP_MS_PER_CHAR_MAX), clipped))
    });
    spans
        .into_iter()
        .zip(base)
        .enumerate()
        .map(|(i, (s, b))| {
            let line = &ctx.inputs[i];
            let (start, end) = (line.start, window_end(ctx, i));
            let n = chars_of(&line.text);
            let active: f64 = ctx.spans.iter().map(|&(a, b)| ((b as f64).min(end) - (a as f64).max(start)).max(0.0)).sum();
            if active < MIN_VOCAL_MS || active < n * MIN_VOCAL_MS_PER_CHAR {
                b
            } else {
                s
            }
        })
        .collect()
}

fn c_with(ctx: &Context, params: &vizamba_audio::align::Params) -> Vec<Pred> {
    use vizamba_audio::align;
    let lines: Vec<align::LineIn> = ctx.inputs.iter().map(|l| align::LineIn { start_ms: l.start, text: l.text.clone() }).collect();
    let out = align::align(ctx.track, &lines, ctx.turkish, params);
    let base = b0(ctx);
    out.into_iter()
        .zip(base)
        .zip(ctx.inputs)
        .map(|((o, b), input)| {
            if o.weak || o.syllables.is_empty() {
                return b;
            }
            let n = input.text.chars().count();
            let mut words = Vec::with_capacity(n + 1);
            let mut k = 0;
            for c in 0..=n {
                while k + 1 < o.syllables.len() && o.syllables[k].1 < c {
                    k += 1;
                }
                words.push(o.syllables[k].0);
            }
            Pred { words, end: o.span.1 }
        })
        .collect()
}

fn oracle(ctx: &Context) -> Vec<Pred> {
    ctx.inputs
        .iter()
        .zip(ctx.truth)
        .map(|(l, &(s, e))| {
            let starts = syllables::syllable_starts(&l.text, ctx.turkish);
            let k = starts.len().max(1) as f64;
            let n = l.text.chars().count();
            let mut words = Vec::with_capacity(n + 1);
            let mut i = 0;
            for c in 0..=n {
                while i + 1 < starts.len() && starts[i] < c {
                    i += 1;
                }
                words.push(s + (e - s) * i as f64 / k);
            }
            Pred { words, end: e }
        })
        .collect()
}

fn methods() -> Vec<(&'static str, Method)> {
    use vizamba_audio::align::Params;
    let full = Params::default();
    let plain = Params { calibrate: false, ..Params::default() };
    vec![
        ("B0 estimate", Box::new(b0) as Method),
        ("B1 vocal band", Box::new(b1)),
        ("O true span even", Box::new(oracle)),
        ("C1 aligned", Box::new(move |c: &Context| c_with(c, &full))),
        ("C1 no calibr.", Box::new(move |c: &Context| c_with(c, &plain))),
    ]
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn gauss(&mut self) -> f64 {
        let (a, b) = (self.next().max(1e-12), self.next());
        (-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos()
    }
}

fn hash(id: &str) -> u64 {
    id.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

fn in_split(id: &str, split: &str) -> bool {
    match split {
        "dev" => hash(id) % 10 < 6,
        "test" => hash(id) % 10 >= 6,
        _ => true,
    }
}

fn load_songs(lyrics: &Path, audio: &Path, split: &str) -> Vec<Song> {
    let mut audio_files: BTreeMap<String, PathBuf> = BTreeMap::new();
    for e in std::fs::read_dir(audio).into_iter().flatten().flatten() {
        if let Some(stem) = e.path().file_stem().map(|s| s.to_string_lossy().to_string()) {
            audio_files.insert(stem, e.path());
        }
    }
    let mut songs = Vec::new();
    for e in std::fs::read_dir(lyrics).into_iter().flatten().flatten() {
        let Ok(text) = std::fs::read_to_string(e.path()) else { continue };
        let Ok(doc) = serde_json::from_str::<Value>(&text) else { continue };
        let Some(id) = doc["id"].as_str().map(String::from) else { continue };
        let Some(path) = audio_files.get(&id).cloned() else { continue };
        if !in_split(&id, split) {
            continue;
        }
        let lines: Vec<Line> = doc["lines"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|l| {
                        let words: Vec<Word> = l["words"].as_array()?.iter().filter_map(|w| Some(Word { at_ms: w["at_ms"].as_f64()?, at_char: w["at_char"].as_u64()? as usize })).collect();
                        Some(Line { end: l["end_ms"].as_f64(), start: l["start_ms"].as_f64().or_else(|| words.first().map(|w| w.at_ms))?, text: l["text"].as_str()?.to_string(), words })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let timed = lines.iter().filter(|l| l.words.len() >= 2).count();
        if lines.len() >= 8 && timed * 10 >= lines.len() * 6 {
            let meta = format!("{} {} {}", doc["meta"]["language"].as_str().unwrap_or(""), doc["meta"]["genre"].as_str().unwrap_or(""), if doc["meta"]["polyphonic"].as_str() == Some("true") { "poly" } else { "" });
            songs.push(Song { meta, id, lines, path });
        }
    }
    songs.sort_by(|a, b| a.id.cmp(&b.id));
    songs
}

#[derive(Default, Clone)]
struct Tally {
    inner: Vec<f64>,
    first: Vec<f64>,
    completed: usize,
    gaps: usize,
    moved_ms: f64,
    moved_gap_lines: usize,
}

fn score(song: &Song, preds: &[Pred], duration_ms: f64) -> Tally {
    let mut t = Tally::default();
    for (i, line) in song.lines.iter().enumerate() {
        if line.words.is_empty() {
            continue;
        }
        let pred = &preds[i];
        for (k, w) in line.words.iter().enumerate() {
            let p = pred.words.get(w.at_char).copied().unwrap_or(pred.end);
            let err = (p - w.at_ms).abs();
            if k == 0 {
                t.first.push(err);
            } else {
                t.inner.push(err);
            }
        }
        let t_last = line.words.last().map_or(line.start, |w| w.at_ms);
        let next_true = song.lines[i + 1..].iter().map(|l| l.start).find(|s| *s > line.start).unwrap_or(t_last + 4000.0);
        let sung_end = line.end.unwrap_or(t_last + 600.0);
        let gap = next_true - sung_end;
        let moved = (pred.end.min(next_true) - (sung_end + 400.0)).max(0.0);
        t.moved_ms += moved;
        if moved > 2000.0 {
            t.moved_gap_lines += 1;
        }
        if gap >= 2500.0 {
            t.gaps += 1;
            if pred.end <= sung_end + 400.0 {
                t.completed += 1;
            }
        }
    }
    let _ = duration_ms;
    t
}

fn pct(v: &[f64], within: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    100.0 * v.iter().filter(|e| **e <= within).count() as f64 / v.len() as f64
}

fn median(v: &[f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    s[s.len() / 2]
}

struct Cached {
    track: vizamba_audio::track::VocalTrack,
    vocals: Vec<(u32, u32)>,
    duration_ms: f64,
    analysis_ms: f64,
}

fn load_analysis(song: &Song, dir: &Path, refresh: bool) -> Option<Cached> {
    let file = dir.join(format!("v{}-{}.bin", vizamba_audio::track::ALGORITHM, song.id));
    if !refresh {
        if let Ok(bytes) = std::fs::read(&file) {
            let f = |at: usize| bytes.get(at..at + 4).and_then(|x| x.try_into().ok()).map(u32::from_le_bytes);
            let count = f(0)? as usize;
            let mut vocals = Vec::new();
            for i in 0..count {
                vocals.push((f(4 + i * 8)?, f(8 + i * 8)?));
            }
            let at = 4 + count * 8;
            let duration_ms = f64::from_le_bytes(bytes.get(at..at + 8)?.try_into().ok()?);
            let analysis_ms = f64::from_le_bytes(bytes.get(at + 8..at + 16)?.try_into().ok()?);
            let track = vizamba_audio::track::VocalTrack::from_bytes(bytes.get(at + 16..)?)?;
            return Some(Cached { track, vocals, duration_ms, analysis_ms });
        }
    }
    let started = Instant::now();
    let analysis = vizamba_audio::analyze(&song.path).ok()?;
    let analysis_ms = started.elapsed().as_secs_f64() * 1000.0;
    let duration_ms = analysis.levels.len() as f64 * 1000.0 / vizamba_audio::LEVELS_PER_SEC as f64;
    let mut out = Vec::new();
    out.extend_from_slice(&(analysis.vocals.len() as u32).to_le_bytes());
    for (a, b) in &analysis.vocals {
        out.extend_from_slice(&a.to_le_bytes());
        out.extend_from_slice(&b.to_le_bytes());
    }
    out.extend_from_slice(&duration_ms.to_le_bytes());
    out.extend_from_slice(&analysis_ms.to_le_bytes());
    out.extend_from_slice(&analysis.track.to_bytes());
    let _ = std::fs::write(file, out);
    Some(Cached { track: analysis.track, vocals: analysis.vocals, duration_ms, analysis_ms })
}

struct Prepared {
    song: usize,
    track: vizamba_audio::track::VocalTrack,
    inputs: Vec<Input>,
    truth: Vec<(f64, f64)>,
    turkish: bool,
    vocals: Vec<(u32, u32)>,
    duration_ms: f64,
}

fn objective(songs: &[Song], prepared: &[Prepared], params: &vizamba_audio::align::Params, mix: [f32; 5], delta: f32, gap: f32) -> (f64, f64, f64) {
    let chunk = prepared.len().div_ceil(8).max(1);
    let parts: Vec<Vec<(f64, f64, f64)>> = std::thread::scope(|scope| {
        let handles: Vec<_> = prepared
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .map(|p| {
                            let track = p.track.clone().with_mix(mix, delta, gap);
                            let ctx = Context { truth: &p.truth, track: &track, inputs: &p.inputs, turkish: p.turkish, spans: &p.vocals };
                            let preds = c_with(&ctx, params);
                            let t = score(&songs[p.song], &preds, p.duration_ms);
                            (pct(&t.inner, 150.0), pct(&t.inner, 300.0), if t.gaps == 0 { 100.0 } else { 100.0 * t.completed as f64 / t.gaps as f64 })
                        })
                        .collect()
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap_or_default()).collect()
    });
    let all: Vec<(f64, f64, f64)> = parts.into_iter().flatten().collect();
    let n = all.len().max(1) as f64;
    (all.iter().map(|x| x.0).sum::<f64>() / n, all.iter().map(|x| x.1).sum::<f64>() / n, all.iter().map(|x| x.2).sum::<f64>() / n)
}

fn tune(songs: &[Song], prepared: &[Prepared], only: Option<&str>) {
    use vizamba_audio::align::Params;
    type Mix = ([f32; 5], f32, f32);
    type Setter = fn(&mut Params, &mut Mix, f64);
    let grid: Vec<(&str, Vec<f64>, Setter)> = vec![
        ("w salience", vec![0.0, 0.5, 1.0, 1.5, 2.0], |p, _, v| p.weights[0] = v as f32),
        ("w fluct", vec![0.0, 0.4, 0.8, 1.2, 1.6], |p, _, v| p.weights[1] = v as f32),
        ("w modulation", vec![0.0, 0.3, 0.6, 1.0], |p, _, v| p.weights[2] = v as f32),
        ("w band", vec![0.0, 0.4, 0.8, 1.2], |p, _, v| p.weights[3] = v as f32),
        ("w centre", vec![0.0, 0.3, 0.6, 1.0, 1.5], |p, _, v| p.weights[4] = v as f32),
        ("syllable s", vec![0.18, 0.22, 0.26, 0.3, 0.36, 0.45], |p, _, v| p.syllable_s = v as f32),
        ("energy w", vec![1.0, 2.0, 3.0, 5.0, 8.0], |p, _, v| p.energy_weight = v),
        ("start sigma", vec![0.1, 0.15, 0.2, 0.3, 0.45], |p, _, v| p.start_sigma = v),
        ("length w", vec![0.5, 1.0, 1.5, 2.5, 4.0], |p, _, v| p.length_weight = v),
        ("hold", vec![0.0, 0.5, 1.0, 2.0, 3.0, 4.0], |p, _, v| p.hold = v as f32),
        ("min conf", vec![0.0, 0.1, 0.2, 0.35, 0.5, 2.0], |p, _, v| p.min_confidence = v as f32),
        ("virtual", vec![0.5, 1.0, 1.5, 2.5], |p, _, v| p.virtual_cost = v),
        ("skip", vec![0.0, 0.1, 0.3, 0.6], |p, _, v| p.skip_cost = v),
        ("match sigma", vec![0.25, 0.5, 0.8, 1.2], |p, _, v| p.match_sigma = v),
        ("strength w", vec![0.0, 1.0, 2.0, 4.0], |p, _, v| p.strength_weight = v),
        ("mix flux", vec![0.0, 0.5, 1.0, 2.0], |_, o, v| o.0[0] = v as f32),
        ("mix raw", vec![0.0, 0.5, 1.0, 2.0], |_, o, v| o.0[1] = v as f32),
        ("mix env", vec![0.0, 0.5, 1.0, 2.0], |_, o, v| o.0[2] = v as f32),
        ("mix sal rise", vec![0.0, 0.5, 1.0, 2.0], |_, o, v| o.0[3] = v as f32),
        ("mix pitch", vec![0.0, 0.5, 1.0, 2.0], |_, o, v| o.0[4] = v as f32),
        ("onset delta", vec![0.3, 0.6, 1.0, 1.5, 2.5, 4.0], |_, o, v| o.1 = v as f32),
        ("onset gap", vec![0.08, 0.12, 0.15, 0.2, 0.25], |_, o, v| o.2 = v as f32),
    ];
    let mut params = Params::default();
    let mut onset: Mix = (vizamba_audio::track::ONSET_MIX, vizamba_audio::track::ONSET_DELTA, vizamba_audio::track::MIN_ONSET_GAP_S);
    let score_of = |r: (f64, f64, f64)| (r.0 + r.1) / 2.0;
    let mut best = objective(songs, prepared, &params, onset.0, onset.1, onset.2);
    println!("start: <150 {:.1}  <300 {:.1}  done {:.1}", best.0, best.1, best.2);
    for pass in 1..=2 {
        for (name, values, set) in &grid {
            if only.is_some_and(|o| !o.split(',').any(|n| n == *name)) {
                continue;
            }
            let mut chosen = None;
            for v in values {
                let (mut p, mut o) = (params.clone(), onset);
                set(&mut p, &mut o, *v);
                let r = objective(songs, prepared, &p, o.0, o.1, o.2);
                if score_of(r) > score_of(best) + 0.05 {
                    best = r;
                    chosen = Some((p, o, *v));
                }
            }
            if let Some((p, o, v)) = chosen {
                params = p;
                onset = o;
                println!("pass {pass}: {name} = {v} -> <150 {:.1}  <300 {:.1}  done {:.1}", best.0, best.1, best.2);
            }
        }
    }
    println!("\nbest: {params:?}\nonset mix {:?} delta {} gap {}", onset.0, onset.1, onset.2);
}

fn onset_f1(songs: &[Song], prepared: &[Prepared]) {
    let tolerance = 0.07f64;
    let score = |mix: [f32; 5], delta: f32, gap: f32| -> (f64, f64, f64) {
        let chunk = prepared.len().div_ceil(8).max(1);
        let parts: Vec<Vec<(f64, f64)>> = std::thread::scope(|scope| {
            let handles: Vec<_> = prepared
                .chunks(chunk)
                .map(|part| {
                    scope.spawn(move || {
                        part.iter()
                            .map(|p| {
                                let track = p.track.clone().with_mix(mix, delta, gap);
                                let words: Vec<f64> = songs[p.song].lines.iter().flat_map(|l| l.words.iter().map(|w| w.at_ms / 1000.0)).collect();
                                let (lo, hi) = (words.first().copied().unwrap_or(0.0) - 0.3, words.last().copied().unwrap_or(0.0) + 0.3);
                                let onsets: Vec<f64> = track.onsets.iter().map(|o| o.0 as f64).filter(|o| *o >= lo && *o <= hi).collect();
                                let hit = |t: f64, set: &[f64]| set.iter().any(|x| (x - t).abs() <= tolerance);
                                let recall = words.iter().filter(|w| hit(**w, &onsets)).count() as f64 / words.len().max(1) as f64;
                                let precision = onsets.iter().filter(|o| hit(**o, &words)).count() as f64 / onsets.len().max(1) as f64;
                                (recall, precision)
                            })
                            .collect()
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap_or_default()).collect()
        });
        let all: Vec<(f64, f64)> = parts.into_iter().flatten().collect();
        let n = all.len().max(1) as f64;
        let (r, p) = (all.iter().map(|x| x.0).sum::<f64>() / n, all.iter().map(|x| x.1).sum::<f64>() / n);
        (r, p, if r + p > 0.0 { 2.0 * r * p / (r + p) } else { 0.0 })
    };
    let deltas = [0.3f32, 0.6, 1.0, 1.5, 2.5, 4.0];
    let best_delta = |mix: [f32; 5]| -> (f32, (f64, f64, f64)) {
        deltas.iter().map(|d| (*d, score(mix, *d, 0.12))).max_by(|a, b| a.1 .2.total_cmp(&b.1 .2)).unwrap_or((1.0, (0.0, 0.0, 0.0)))
    };
    let names = ["flux V", "flux raw", "envelope", "salience rise", "pitch change"];
    for (i, n) in names.iter().enumerate() {
        let mut mix = [0.0f32; 5];
        mix[i] = 1.0;
        let (d, r) = best_delta(mix);
        println!("{n:<14} best delta {d}: recall {:.0}%  precision {:.0}%  F1 {:.3}", 100.0 * r.0, 100.0 * r.1, r.2);
    }
    let mut mix = [1.0f32, 0.0, 0.0, 0.0, 0.0];
    let (mut d, mut best) = best_delta(mix);
    println!("start {mix:?} delta {d} F1 {:.3}", best.2);
    for pass in 1..=3 {
        for i in 0..5 {
            for v in [0.0f32, 0.25, 0.5, 1.0, 2.0] {
                let mut m = mix;
                m[i] = v;
                if m.iter().all(|x| *x == 0.0) {
                    continue;
                }
                let (dd, r) = best_delta(m);
                if r.2 > best.2 + 0.001 {
                    mix = m;
                    d = dd;
                    best = r;
                    println!("pass {pass}: {} = {v} delta {d} -> recall {:.0}%  precision {:.0}%  F1 {:.3}", names[i], 100.0 * r.0, 100.0 * r.1, r.2);
                }
            }
        }
    }
    println!("\nbest mix {mix:?} delta {d}");
}

fn span_diag(songs: &[Song], prepared: &[Prepared]) {
    use vizamba_audio::align;
    let params = align::Params::default();
    let mut by_pos: Vec<Vec<f64>> = vec![Vec::new(); 5];
    let mut signed_pos: Vec<Vec<f64>> = vec![Vec::new(); 5];
    let (mut starts, mut ends, mut durs) = (Vec::new(), Vec::new(), Vec::new());
    for p in prepared {
        let lines: Vec<align::LineIn> = p.inputs.iter().map(|l| align::LineIn { start_ms: l.start, text: l.text.clone() }).collect();
        let out = align::align(&p.track, &lines, p.turkish, &params);
        let ctx_inputs: Vec<Input> = p.inputs.iter().map(|i| Input { start: i.start, text: i.text.clone() }).collect();
        let c = Context { truth: &p.truth, track: &p.track, inputs: &ctx_inputs, turkish: p.turkish, spans: &p.vocals };
        let preds = c_with(&c, &params);
        for (li, ((o, t), line)) in out.iter().zip(&p.truth).zip(&songs[p.song].lines).enumerate() {
            if o.weak || line.words.is_empty() {
                continue;
            }
            let nw = line.words.len();
            for (wi, w) in line.words.iter().enumerate() {
                let pos = if nw == 1 { 0 } else { (wi * 4 + (nw - 1) / 2) / (nw - 1) };
                let pred = preds[li].words.get(w.at_char).copied().unwrap_or(preds[li].end);
                by_pos[pos.min(4)].push((pred - w.at_ms).abs());
                signed_pos[pos.min(4)].push(pred - w.at_ms);
            }
            starts.push(o.span.0 - t.0);
            ends.push(o.span.1 - t.1);
            durs.push((o.span.1 - o.span.0) - (t.1 - t.0));
        }
    }
    let stat = |name: &str, v: &[f64]| {
        let abs: Vec<f64> = v.iter().map(|x| x.abs()).collect();
        let mean = v.iter().sum::<f64>() / v.len().max(1) as f64;
        println!("{name}: n {}  mean {:+.0} ms  median abs {:.0} ms  within 150 ms {:.0}%  within 300 ms {:.0}%  within 600 ms {:.0}%", v.len(), mean, median(&abs), pct(&abs, 150.0), pct(&abs, 300.0), pct(&abs, 600.0));
    };
    for (i, v) in by_pos.iter().enumerate() {
        let signed = signed_pos[i].iter().sum::<f64>() / signed_pos[i].len().max(1) as f64;
        println!("word position {}/4: n {}  within 150 ms {:.0}%  within 300 ms {:.0}%  median abs {:.0} ms  mean signed {:+.0} ms", i, v.len(), pct(v, 150.0), pct(v, 300.0), median(v), signed);
    }
    stat("span start", &starts);
    stat("span end  ", &ends);
    stat("duration  ", &durs);
}

fn peak_rss_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("VmHWM:")).and_then(|l| l.split_whitespace().nth(1).and_then(|v| v.parse().ok())))
        .unwrap_or(0)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let home = std::env::var("HOME").unwrap_or_default();
    let audio = flag("--audio").unwrap_or(format!("{home}/.cache/vizamba/songs"));
    let lyrics = flag("--lyrics").unwrap_or("eval-data/lyrics".to_string());
    let split = flag("--split").unwrap_or("dev".to_string());
    let label = flag("--label").unwrap_or("run".to_string());
    let jitter = !args.iter().any(|a| a == "--no-jitter");
    let songs = load_songs(Path::new(&lyrics), Path::new(&audio), &split);
    if songs.is_empty() {
        eprintln!("no word-timed songs found (lyrics {lyrics}, audio {audio}, split {split})");
        return;
    }
    println!("{} songs ({split}), jitter {}", songs.len(), if jitter { "on" } else { "off" });

    let methods = methods();
    let mut results: Vec<(String, PerSong)> = methods.iter().map(|(n, _)| (n.to_string(), Vec::new())).collect();
    let mut analysis_ms = Vec::new();
    let mut onset_stats: Vec<(f64, f64, f64)> = Vec::new();
    let mut lag_hist = [0usize; 25];
    let refresh = args.iter().any(|a| a == "--refresh");
    let exact = args.iter().any(|a| a == "--exact" || a == "--tune" || a == "--onset-f1");
    let onset_delta: f32 = flag("--onset-delta").and_then(|v| v.parse().ok()).unwrap_or(vizamba_audio::track::ONSET_DELTA);
    let onset_gap: f32 = flag("--onset-gap").and_then(|v| v.parse().ok()).unwrap_or(vizamba_audio::track::MIN_ONSET_GAP_S);
    let cache_dir = Path::new("eval-data/cache");
    let _ = std::fs::create_dir_all(cache_dir);
    let loaded: Vec<Option<Cached>> = std::thread::scope(|scope| {
        let chunk = songs.len().div_ceil(8).max(1);
        let handles: Vec<_> = songs
            .chunks(chunk)
            .map(|part| scope.spawn(move || part.iter().map(|s| load_analysis(s, cache_dir, refresh)).collect::<Vec<_>>()))
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    });
    let mut prepared: Vec<Prepared> = Vec::new();
    for (song_index, (song, cached)) in songs.iter().zip(loaded).enumerate() {
        let Some(cached) = cached else {
            eprintln!("could not analyse {}", song.id);
            continue;
        };
        analysis_ms.push(cached.analysis_ms);
        let duration_ms = cached.duration_ms;
        let track = if exact { cached.track.clone().with_mix(vizamba_audio::track::ONSET_MIX, onset_delta, onset_gap) } else { vizamba_audio::track::VocalTrack::from_compact(&cached.track.to_compact()).unwrap_or_default().with_onsets(onset_delta, onset_gap) };
        {
            let truth_words: Vec<f64> = song.lines.iter().flat_map(|l| l.words.iter().map(|w| w.at_ms / 1000.0)).collect();
            let onsets: Vec<f64> = track.onsets.iter().map(|o| o.0 as f64).collect();
            let near = |t: f64, set: &[f64], tol: f64| set.iter().any(|x| (x - t).abs() <= tol);
            let recall = truth_words.iter().filter(|t| near(**t, &onsets, 0.1)).count() as f64 / truth_words.len().max(1) as f64;
            let (lo, hi) = (truth_words.first().copied().unwrap_or(0.0), truth_words.last().copied().unwrap_or(0.0));
            let inside: Vec<f64> = onsets.iter().copied().filter(|o| *o >= lo && *o <= hi).collect();
            let precision = inside.iter().filter(|o| near(**o, &truth_words, 0.1)).count() as f64 / inside.len().max(1) as f64;
            let density = inside.len() as f64 / truth_words.len().max(1) as f64;
            onset_stats.push((recall, precision, density));
            for t in &truth_words {
                let nearest = onsets.iter().map(|o| o - t).min_by(|a, b| a.abs().total_cmp(&b.abs()));
                if let Some(d) = nearest {
                    let bin = ((d * 1000.0 + 312.5) / 25.0).floor();
                    if (0.0..25.0).contains(&bin) {
                        lag_hist[bin as usize] += 1;
                    }
                }
            }
        }
        let mut rng = Rng(hash(&song.id) | 1);
        let inputs: Vec<Input> = song
            .lines
            .iter()
            .map(|l| {
                let j = if jitter { (rng.gauss() * 150.0).clamp(-400.0, 400.0) } else { 0.0 };
                Input { start: (l.words.first().map_or(l.start, |w| w.at_ms) + j).max(0.0), text: l.text.clone() }
            })
            .collect();
        let all_text: String = song.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join(" ");
        let truth: Vec<(f64, f64)> = song.lines.iter().map(|l| (l.words.first().map_or(l.start, |w| w.at_ms), l.end.unwrap_or(l.start))).collect();
        let turkish = syllables::is_turkish(&all_text);
        prepared.push(Prepared { song: song_index, track: if exact { cached.track.clone() } else { track.clone() }, inputs: inputs.iter().map(|i| Input { start: i.start, text: i.text.clone() }).collect(), truth: truth.clone(), turkish, vocals: cached.vocals.clone(), duration_ms });
        let ctx = Context { truth: &truth, track: &track, inputs: &inputs, turkish, spans: &cached.vocals };
        for (k, (_, run)) in methods.iter().enumerate() {
            let t0 = Instant::now();
            let preds = run(&ctx);
            let tally = score(song, &preds, duration_ms);
            results[k].1.push((song.id.clone(), tally, duration_ms + t0.elapsed().as_secs_f64() * 0.0));
        }
    }

    if args.iter().any(|a| a == "--span-diag") {
        span_diag(&songs, &prepared);
        return;
    }
    if args.iter().any(|a| a == "--onset-f1") {
        onset_f1(&songs, &prepared);
        return;
    }
    if args.iter().any(|a| a == "--tune") {
        tune(&songs, &prepared, flag("--only").as_deref());
        return;
    }
    println!();
    println!("{:<18} {:>6} {:>6} {:>7} {:>7} {:>6} {:>6} {:>8} {:>9}", "method", "<150", "<300", "mean", "median", "first<300", "done%", "stuck%", "gap>2s");
    let mut summary = Vec::new();
    for (name, per_song) in &results {
        let n = per_song.len().max(1) as f64;
        let avg = |f: &dyn Fn(&Tally, f64) -> f64| per_song.iter().map(|(_, t, d)| f(t, *d)).sum::<f64>() / n;
        let p150 = avg(&|t, _| pct(&t.inner, 150.0));
        let p300 = avg(&|t, _| pct(&t.inner, 300.0));
        let mean = avg(&|t, _| t.inner.iter().sum::<f64>() / t.inner.len().max(1) as f64);
        let med = avg(&|t, _| median(&t.inner));
        let first300 = avg(&|t, _| pct(&t.first, 300.0));
        let done = avg(&|t, _| if t.gaps == 0 { 100.0 } else { 100.0 * t.completed as f64 / t.gaps as f64 });
        let stuck = avg(&|t, d| 100.0 * t.moved_ms / d.max(1.0));
        let gap2: usize = per_song.iter().map(|(_, t, _)| t.moved_gap_lines).sum();
        println!("{:<18} {:>5.1}% {:>5.1}% {:>6.0}ms {:>6.0}ms {:>8.1}% {:>5.1}% {:>7.2}% {:>9}", name, p150, p300, mean, med, first300, done, stuck, gap2);
        summary.push(json!({"method": name, "p150": p150, "p300": p300, "mean_ms": mean, "median_ms": med, "first300": first300, "completion": done, "stuck_pct": stuck, "gap_over_2s_lines": gap2}));
    }
    let cpu_mean = analysis_ms.iter().sum::<f64>() / analysis_ms.len().max(1) as f64;
    let cpu_max = analysis_ms.iter().cloned().fold(0.0, f64::max);
    let m = |f: fn(&(f64, f64, f64)) -> f64| onset_stats.iter().map(f).sum::<f64>() / onset_stats.len().max(1) as f64;
    if args.iter().any(|a| a == "--per-song") {
        println!();
        let find = |name: &str| results.iter().find(|r| r.0 == name).map(|r| &r.1);
        if let (Some(b0), Some(c1), Some(o)) = (find("B0 estimate"), find("C1 aligned"), find("O true span even")) {
            for ((b, c), o) in b0.iter().zip(c1.iter()).zip(o.iter()) {
                let song = songs.iter().find(|s| s.id == b.0);
                println!("{:<42} {:<28} B0 {:>5.1}  C1 {:>5.1}  O {:>5.1}  done {:>5.1}", b.0.chars().take(42).collect::<String>(), song.map_or("", |s| s.meta.as_str()), pct(&b.1.inner, 300.0), pct(&c.1.inner, 300.0), pct(&o.1.inner, 300.0), if c.1.gaps == 0 { 100.0 } else { 100.0 * c.1.completed as f64 / c.1.gaps as f64 });
            }
        }
    }
    println!("\nonsets: {:.0}% of word starts have one within 100 ms, {:.0}% of onsets inside the lyrics are near a word start, {:.2} onsets per word", 100.0 * m(|s| s.0), 100.0 * m(|s| s.1), m(|s| s.2));
    let total: usize = lag_hist.iter().sum::<usize>().max(1);
    println!("onset minus word start, ms (25 ms bins from -300):");
    for (i, c) in lag_hist.iter().enumerate() {
        println!("{:>5} {:>5.1}% {}", i as i32 * 25 - 300, 100.0 * *c as f64 / total as f64, "#".repeat(300 * *c / total));
    }
    println!("analysis (decode + loudness + vocal band): mean {cpu_mean:.0} ms, max {cpu_max:.0} ms per song; peak memory {} MB", peak_rss_kb() / 1024);

    let out = Path::new("eval-data/results");
    let _ = std::fs::create_dir_all(out);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let previous = std::fs::read_dir(out)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .max();
    let doc = json!({"label": label, "split": split, "songs": songs.len(), "jitter": jitter, "summary": summary, "analysis_ms_mean": cpu_mean, "peak_mb": peak_rss_kb() / 1024});
    if let Some(prev) = previous.and_then(|p| std::fs::read_to_string(&p).ok().map(|t| (p, t))).and_then(|(p, t)| serde_json::from_str::<Value>(&t).ok().map(|v| (p, v))) {
        println!("\ncompared with {} ({}):", prev.0.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), prev.1["label"].as_str().unwrap_or("?"));
        for s in &summary {
            if let Some(old) = prev.1["summary"].as_array().and_then(|a| a.iter().find(|o| o["method"] == s["method"])) {
                println!("  {:<18} <150 {:+.1}  <300 {:+.1}  done {:+.1}  stuck {:+.2}", s["method"].as_str().unwrap_or(""), s["p150"].as_f64().unwrap_or(0.0) - old["p150"].as_f64().unwrap_or(0.0), s["p300"].as_f64().unwrap_or(0.0) - old["p300"].as_f64().unwrap_or(0.0), s["completion"].as_f64().unwrap_or(0.0) - old["completion"].as_f64().unwrap_or(0.0), s["stuck_pct"].as_f64().unwrap_or(0.0) - old["stuck_pct"].as_f64().unwrap_or(0.0));
            }
        }
    }
    let file = out.join(format!("{stamp}-{label}.json"));
    if std::fs::write(&file, serde_json::to_string_pretty(&doc).unwrap_or_default()).is_ok() {
        println!("\nsaved {}", file.display());
    }
}
