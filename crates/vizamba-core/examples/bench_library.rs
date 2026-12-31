use std::time::Instant;

use vizamba_core::subsonic::Client;
use vizamba_storage::Storage;

#[path = "../tests/fake_server/mod.rs"]
mod fake_server;

fn resident_mb() -> f64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let kb = status.lines().find_map(|l| l.strip_prefix("VmRSS:")).and_then(|v| v.trim().trim_end_matches("kB").trim().parse::<f64>().ok()).unwrap_or(0.0);
    kb / 1024.0
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn main() {
    let songs: usize = std::env::args().nth(1).and_then(|v| v.parse().ok()).unwrap_or(100_000);
    let server = fake_server::FakeServer::start(songs);
    // A delay for every answer (ms) and a number of playlists, as a second and third argument: what a network costs.
    let more = |n: usize| std::env::args().nth(n).and_then(|v| v.parse().ok()).unwrap_or(0);
    server.delay_ms.store(more(2), std::sync::atomic::Ordering::Relaxed);
    server.playlists.store(more(3), std::sync::atomic::Ordering::Relaxed);
    let shape = &server.shape;

    let dir = std::env::temp_dir().join(format!("vizamba-bench-{}-{songs}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let storage = Storage::open(&dir.join("library.redb")).expect("a private database");
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().expect("runtime");
    let client = Client::new(&server.url(), "bench", "bench").expect("client");

    println!("library: {} songs, {} albums, {} artists", shape.songs, shape.albums, shape.artists);
    println!("memory at start: {:.0} MB", resident_mb());

    // 1. Sync: what is asked of the server, parsed and staged page by page (the server here answers at once, so
    //    this is Vizamba's share of the time).
    let t = Instant::now();
    let steps = std::sync::atomic::AtomicUsize::new(0);
    let stage = storage.sync_stage().expect("stage");
    let fetched = rt
        .block_on(vizamba_core::sync::fetch_all(&client, &stage, "bench", 1, |_| {
            steps.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }))
        .expect("sync");
    println!("sync fetch + parse + stage ({} progress lines): {:.0} ms, memory {:.0} MB", steps.load(std::sync::atomic::Ordering::Relaxed), ms(t), resident_mb());

    // 2. Store: the stage's pages go into the library in one transaction.
    let t = Instant::now();
    storage.library().replace_from_stage(&stage, &fetched.playlists, &fetched.favourites, 1).expect("store");
    println!("store (replace_from_stage): {:.0} ms, memory {:.0} MB", ms(t), resident_mb());
    stage.finish();

    // 3. Load into memory (what happens at every start and after every sync).
    let t = Instant::now();
    let snapshot = storage.library().snapshot_with(false).expect("load");
    println!("load into memory (snapshot_with): {:.0} ms, memory {:.0} MB", ms(t), resident_mb());

    // 4. First paint of the three lists: the rows the page asks for first (300 songs, the first albums and artists) with their strings.
    let t = Instant::now();
    let rows: usize = snapshot.songs.iter().take(300).map(|s| s.title.len() + s.artist.as_deref().map_or(0, str::len)).sum::<usize>()
        + snapshot.albums.iter().take(300).map(|a| a.name.len()).sum::<usize>()
        + snapshot.artists.iter().take(300).map(|a| a.name.len()).sum::<usize>();
    println!("first rows of Songs, Albums, Artists ({rows} bytes of text): {:.3} ms", ms(t));
    let t = Instant::now();
    let genres = snapshot.genres.len();
    let detail = snapshot.album_detail("al7").map(|d| d.songs.len());
    println!("genres ({genres}) and one album ({detail:?}): {:.3} ms", ms(t));

    // 5. Search: a common word, a rare one, a word with an accent, and nothing.
    for query in ["love", "love night", "cafe", "zzzzqq", "ångström"] {
        let mut best = f64::MAX;
        let mut found = 0;
        for _ in 0..3 {
            let t = Instant::now();
            let r = snapshot.search(query, 50);
            best = best.min(ms(t));
            found = r.songs.len() + r.albums.len() + r.artists.len();
        }
        println!("search {query:?}: {best:.0} ms (best of 3, {found} shown)");
    }

    // 6. Opening the database again (a cold start without a sync): load only.
    drop(snapshot);
    drop(storage);
    let t = Instant::now();
    let storage = Storage::open(&dir.join("library.redb")).expect("reopen");
    let opened = ms(t);
    let t = Instant::now();
    let snapshot = storage.library().snapshot_with(false).expect("load again");
    println!("cold start: open {opened:.0} ms, load {:.0} ms, {} songs, memory {:.0} MB", ms(t), snapshot.songs.len(), resident_mb());
    let _ = std::fs::remove_dir_all(&dir);
}
