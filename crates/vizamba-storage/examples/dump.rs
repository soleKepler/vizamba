//! Print what a Vizamba database holds (handy for checking a migration).
//! Usage: cargo run -p vizamba-storage --example dump -- path/to/vizamba.redb
//! (The app must not be running: the database is locked while it is.)
use vizamba_storage::Storage;

fn main() {
    let Some(path) = std::env::args().nth(1) else { return eprintln!("usage: dump <file.redb>") };
    let s = match Storage::open(std::path::Path::new(&path)) {
        Ok(s) => s,
        Err(e) => return eprintln!("{e}"),
    };
    println!("schema version: {}", s.schema_version().unwrap_or(0));
    println!("legacy import done: {:?}", s.legacy_imported());
    let lib = s.library().snapshot().map(|l| (l.counts, l.last_sync));
    println!("library: {lib:?}");
    println!("pins: {:?}", s.state().pins().map(|p| p.into_iter().map(|p| p.name).collect::<Vec<_>>()));
    println!("unsent plays: {:?}", s.state().pending_scrobbles().map(|p| p.len()));
    println!("kept albums: {:?}", s.cache().offline_albums().map(|a| a.into_iter().map(|a| a.name).collect::<Vec<_>>()));
    println!("loudness of s1: {:?}", s.library().loudness("s1"));
    let q = s.queue().load().map(|q| q.map(|q| (q.entries.len(), q.current, q.position_ms)));
    println!("queue (entries, current, position ms): {q:?}");
}
