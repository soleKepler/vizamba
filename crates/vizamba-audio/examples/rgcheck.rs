//! Print the RMS level of a file rendered with and without ReplayGain.
//! Usage: cargo run --release -p vizamba-audio --example rgcheck -- file.flac
use vizamba_audio::{render_offline_full, CrossfadeMode, ReplayGainMode, Track};

fn rms(v: &[f32]) -> f32 {
    (v.iter().map(|x| x * x).sum::<f32>() / v.len().max(1) as f32).sqrt()
}

fn main() {
    let path = std::env::args().nth(1).expect("file");
    let t = [Track { id: 0, path: path.into() }];
    for (name, mode) in [("off", ReplayGainMode::Off), ("track", ReplayGainMode::Track), ("album", ReplayGainMode::Album)] {
        let (out, _) = render_offline_full(&t, 48000, 0, CrossfadeMode::Overlap, mode, 0.0);
        let r = rms(&out);
        println!("{name:6} rms {:.5}  ({:+.2} dB)", r, 20.0 * r.max(1e-9).log10());
    }
}
