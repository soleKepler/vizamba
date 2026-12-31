//! Headless sanity check of seek/pause/finish (needs an output device).
use std::time::Duration;
use vizamba_audio::{Player, Track};

fn main() -> anyhow::Result<()> {
    env_logger::init();
    let path = std::env::args().nth(1).expect("usage: selftest <file>");
    let p = Player::new()?;
    p.play(Track { id: 0, path: path.into() });
    let s = |ms| std::thread::sleep(Duration::from_millis(ms));
    s(1000);
    println!("after 1s play:        pos {:.2}s  dur {:?}", p.position().as_secs_f64(), p.duration());
    p.seek(Duration::from_secs(100));
    s(1000);
    println!("seek 100s, +1s:       pos {:.2}s (expect ~101)", p.position().as_secs_f64());
    p.set_paused(true);
    s(200);
    let a = p.position();
    s(500);
    println!("paused:               pos {:.2}s -> {:.2}s (should be equal)", a.as_secs_f64(), p.position().as_secs_f64());
    p.set_paused(false);
    s(500);
    println!("resumed +0.5s:        pos {:.2}s", p.position().as_secs_f64());
    p.seek(Duration::ZERO);
    s(500);
    println!("seek 0, +0.5s:        pos {:.2}s", p.position().as_secs_f64());
    let end = p.duration().unwrap() - Duration::from_secs(2);
    p.seek(end);
    for _ in 0..50 {
        if p.is_finished() { break; }
        s(100);
    }
    println!("seek to end-2s:       finished={} pos {:.2}s", p.is_finished(), p.position().as_secs_f64());
    p.seek(Duration::from_secs(10));
    s(800);
    println!("seek after finish:    finished={} pos {:.2}s (expect ~10.8)", p.is_finished(), p.position().as_secs_f64());
    Ok(())
}
