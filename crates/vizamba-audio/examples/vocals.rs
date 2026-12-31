fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("usage: vocals <audio file> [lyrics.lrc]");
        return;
    }
    let analysis = match vizamba_audio::analyze(std::path::Path::new(&args[0])) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("could not analyse: {e}");
            return;
        }
    };
    let (params, tuned) = vizamba_audio::vocals::Params::from_env();
    println!("on {:.2}, off {:.2}{}", params.on, params.off, if tuned { " (from the environment)" } else { "" });
    if analysis.vocals.is_empty() {
        println!("no usable vocal spans");
    }
    for (a, b) in &analysis.vocals {
        println!("{:>7.2}s - {:>7.2}s  ({:.2}s)", *a as f32 / 1000.0, *b as f32 / 1000.0, (*b - *a) as f32 / 1000.0);
    }
    let Some(lrc) = args.get(1).and_then(|p| std::fs::read_to_string(p).ok()) else { return };
    let mut lines: Vec<(u32, String)> = Vec::new();
    for l in lrc.lines() {
        let Some(rest) = l.strip_prefix('[') else { continue };
        let Some((stamp, text)) = rest.split_once(']') else { continue };
        let Some((m, s)) = stamp.split_once(':') else { continue };
        let (Ok(m), Ok(s)) = (m.parse::<f32>(), s.parse::<f32>()) else { continue };
        lines.push((((m * 60.0 + s) * 1000.0) as u32, text.trim().to_string()));
    }
    lines.sort_by_key(|l| l.0);
    println!();
    for (i, (start, text)) in lines.iter().enumerate() {
        let end = lines.get(i + 1).map_or(start + 4000, |l| l.0);
        let active: u32 = analysis.vocals.iter().map(|(a, b)| (*b).min(end).saturating_sub((*a).max(*start))).sum();
        let last = analysis.vocals.iter().filter(|(a, _)| *a < end).map(|(_, b)| (*b).min(end)).filter(|b| *b > *start).max();
        println!("{:>7.2}s window {:>5.1}s vocal {:>5.1}s ends {:>7}  {}", *start as f32 / 1000.0, (end - start) as f32 / 1000.0, active as f32 / 1000.0, last.map_or("-".to_string(), |b| format!("{:.2}s", b as f32 / 1000.0)), text);
    }
}
