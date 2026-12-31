//! Render files through the decoder pipeline offline; write raw f32le stereo.
use vizamba_audio::{render_offline, Track};
use std::io::Write;

fn main() {
    let mut a = std::env::args().skip(1);
    let out = a.next().expect("usage: render <out.f32> <rate> <files...>");
    let rate: u32 = a.next().unwrap().parse().unwrap();
    let tracks: Vec<Track> = a.enumerate().map(|(i, p)| Track { id: i as u64, path: p.into() }).collect();
    let (pcm, bounds) = render_offline(&tracks, rate);
    let mut f = std::fs::File::create(out).unwrap();
    for s in &pcm {
        f.write_all(&s.to_le_bytes()).unwrap();
    }
    println!("{} frames; boundaries {:?}", pcm.len() / 2, bounds);
}
