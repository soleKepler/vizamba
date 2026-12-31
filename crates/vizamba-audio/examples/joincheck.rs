//! Headless check of gapless joins, event order and seeking across a join.
use std::time::Duration;
use vizamba_audio::{Event, Player, Track};

fn main() -> anyhow::Result<()> {
    env_logger::init();
    let tracks: Vec<Track> = std::env::args().skip(1).enumerate()
        .map(|(i, p)| Track { id: i as u64, path: p.into() }).collect();
    let p = Player::new()?;
    p.play(tracks[0].clone());
    p.queue_next(tracks.get(1).cloned());
    let s = |ms| std::thread::sleep(Duration::from_millis(ms));
    let drain = |tag: &str| for e in p.poll_events() { println!("  [{tag}] {e:?}"); };
    s(300); drain("start");
    for _ in 0..tracks.len() - 1 {
        let id = p.current_id().unwrap() as usize;
        let dur = p.duration().unwrap();
        println!("track {id}: dur {:.2}s; seeking to 1.5s before end", dur.as_secs_f64());
        p.seek(dur - Duration::from_millis(1500));
        s(1000);
        println!("  pos {:.2}s id {:?}", p.position().as_secs_f64(), p.current_id());
        drain("pre-join");
        s(1200); // crosses the join
        for e in p.poll_events() {
            println!("  [join] {e:?}");
            if let Event::TrackChanged { id } = e { p.queue_next(tracks.get(id as usize + 1).cloned()); }
        }
        println!("  now id {:?} pos {:.2}s", p.current_id(), p.position().as_secs_f64());
    }
    // Seek back across the join: the decoder is on the next track already.
    println!("seek in current (id {:?}) to 20s", p.current_id());
    p.seek(Duration::from_secs(20));
    s(600);
    println!("  id {:?} pos {:.2}s (expect ~20.6)", p.current_id(), p.position().as_secs_f64());
    // Requeue case: decoder runs ahead into the next track, then we seek back.
    if tracks.len() >= 2 {
        p.play(tracks[0].clone());
        p.queue_next(Some(tracks[1].clone()));
        s(300); drain("replay");
        let dur = p.duration().unwrap();
        p.seek(dur - Duration::from_millis(1200));
        s(400); // decoder has now opened track 1 while track 0 is still audible
        p.seek(Duration::from_secs(10));
        s(500);
        println!("seek back before join: id {:?} pos {:.2}s (expect id 0, ~10.5)", p.current_id(), p.position().as_secs_f64());
        p.seek(p.duration().unwrap() - Duration::from_millis(600));
        s(1500);
        println!("then played to the end: id {:?} (expect Some(1))", p.current_id());
    }
    Ok(())
}
