//! Print integrated loudness and peak of audio files.
//! Usage: cargo run --release -p vizamba-audio --example lufs -- a.flac b.flac ...
fn main() {
    for p in std::env::args().skip(1) {
        match vizamba_audio::analyze(std::path::Path::new(&p)) {
            Ok(a) => match a.lufs {
                Some(l) => println!("{l:7.2} LUFS  gain to -18: {:+.2} dB  peak {:.3}  {p}", vizamba_audio::REFERENCE_LUFS - l, a.peak),
                None => println!("  (silent)  {p}"),
            },
            Err(e) => println!("error {e:#}  {p}"),
        }
    }
}
