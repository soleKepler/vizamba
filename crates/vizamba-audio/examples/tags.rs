//! Print the tags and the size of the built-in picture of the files given: `cargo run -p vizamba-audio --example tags -- a.flac b.mp3`
fn main() {
    for path in std::env::args().skip(1) {
        match vizamba_audio::read_tags(std::path::Path::new(&path)) {
            Ok(t) => println!("{path}: {:?} / {:?} / {:?} track {:?}, {:?} s, cover {} bytes", t.title, t.artist, t.album, t.track, t.duration_secs.map(|d| d.round()), t.cover.as_ref().map_or(0, |c| c.len())),
            Err(e) => println!("{path}: {e:#}"),
        }
    }
}
