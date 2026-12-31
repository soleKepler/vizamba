//! Play one or more files back to back, gaplessly.
use std::io::Write;
use std::time::Duration;

use crossterm::event::{self, Event as KeyEv, KeyCode, KeyEventKind};
use crossterm::terminal;
use vizamba_audio::{Event, Player, Track};

fn fmt(d: Duration) -> String {
    format!("{:02}:{:04.1}", d.as_secs() / 60, d.as_secs_f64() % 60.0)
}

fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let tracks: Vec<Track> = std::env::args()
        .skip(1)
        .enumerate()
        .map(|(i, p)| Track { id: i as u64, path: p.into() })
        .collect();
    anyhow::ensure!(!tracks.is_empty(), "usage: play <file> [file...]");

    let player = Player::new()?;
    player.play(tracks[0].clone());
    player.queue_next(tracks.get(1).cloned());
    println!("[space] pause  [<-/->] seek 5s  [up/down] seek 30s  [n] next  [p] previous  [q] quit\r");

    let play_index = |i: usize| {
        player.play(tracks[i].clone());
        player.queue_next(tracks.get(i + 1).cloned());
    };

    terminal::enable_raw_mode()?;
    let result = (|| -> anyhow::Result<()> {
        loop {
            for e in player.poll_events() {
                match e {
                    Event::TrackChanged { id } => {
                        // Preload the one after the track that just started.
                        player.queue_next(tracks.get(id as usize + 1).cloned());
                    }
                    Event::Finished => return Ok(()),
                    // A file that cannot be opened is skipped: the one after it follows.
                    Event::OpenFailed { id, .. } => player.queue_next(tracks.get(id as usize + 1).cloned()),
                    // The engine goes on by itself.
                    Event::CutShort { .. } => {}
                }
            }
            if event::poll(Duration::from_millis(100))? {
                if let KeyEv::Key(k) = event::read()? {
                    if k.kind != KeyEventKind::Press {
                        continue;
                    }
                    let cur = player.current_id().unwrap_or(0) as usize;
                    match k.code {
                        KeyCode::Char('q') => break,
                        KeyCode::Char(' ') => player.set_paused(!player.is_paused()),
                        KeyCode::Left => player.seek_relative(-5.0),
                        KeyCode::Right => player.seek_relative(5.0),
                        KeyCode::Down => player.seek_relative(-30.0),
                        KeyCode::Up => player.seek_relative(30.0),
                        KeyCode::Char('n') if cur + 1 < tracks.len() => play_index(cur + 1),
                        KeyCode::Char('p') if cur > 0 => play_index(cur - 1),
                        _ => {}
                    }
                }
            }
            let id = player.current_id().unwrap_or(0) as usize;
            let name = tracks[id].path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let dur = player.duration().map(fmt).unwrap_or_else(|| "--:--".into());
            print!(
                "\r\x1b[K{} [{}/{}] {} {} / {}",
                if player.is_paused() { "||" } else { ">>" },
                id + 1,
                tracks.len(),
                name,
                fmt(player.position()),
                dur
            );
            std::io::stdout().flush().ok();
        }
        Ok(())
    })();
    terminal::disable_raw_mode()?;
    println!("\nfinished");
    result
}
