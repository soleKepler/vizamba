//! A library sync that is stopped goes on from the page it had reached; one that finishes stores everything.

mod fake_server;

use std::sync::atomic::Ordering;

use vizamba_core::subsonic::Client;
use vizamba_core::sync::{fetch_all, Phase};
use vizamba_storage::Storage;

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap()
}

fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("vizamba-sync-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn a_stopped_sync_asks_only_for_the_pages_it_is_missing() {
    // 1 700 songs are four pages of 500 (the last one short).
    let server = fake_server::FakeServer::start(1700);
    let dir = temp("resume");
    let storage = Storage::open(&dir.join("db.redb")).unwrap();
    let client = Client::new(&server.url(), "u", "p").unwrap();
    let rt = runtime();

    // The server gives out after two pages of songs.
    server.fail_from_song.store(1000, Ordering::Relaxed);
    let stage = storage.sync_stage().unwrap();
    let first = rt.block_on(fetch_all(&client, &stage, "srv", 10, |_| {}));
    assert!(first.is_err(), "the third page of songs fails");
    drop(stage);
    assert_eq!(*server.song_offsets.lock().unwrap(), [0, 500]);

    // The program is started again later: the stage is still there and the sync goes on at offset 1000.
    server.fail_from_song.store(usize::MAX, Ordering::Relaxed);
    let stage = storage.sync_stage().unwrap();
    let resumed_flags = std::sync::Mutex::new(Vec::new());
    let fetched = rt
        .block_on(fetch_all(&client, &stage, "srv", 100, |p| resumed_flags.lock().unwrap().push((p.phase, p.resumed, p.done, p.total))))
        .expect("the second run finishes");
    let mut again = server.song_offsets.lock().unwrap().split_off(2);
    again.sort_unstable();
    again.dedup();
    assert_eq!(again.first(), Some(&1000), "nothing that was kept is asked for again");
    assert!([1000, 1500, 1700].iter().all(|o| again.contains(o)), "and once more, to hear that there is nothing after the last: {again:?}");
    let seen = resumed_flags.lock().unwrap();
    assert!(seen.iter().all(|&(_, resumed, ..)| resumed), "it says it is going on");
    // The first songs line already counts what was kept, against the albums' own total (142 albums of 12).
    assert!(seen.contains(&(Phase::Songs, true, 1000, Some(1704))));

    storage.library().replace_from_stage(&stage, &fetched.playlists, &fetched.favourites, 5).unwrap();
    stage.finish();
    let lib = storage.library().snapshot().unwrap();
    assert_eq!((lib.counts.songs, lib.counts.albums, lib.counts.artists), (1700, 142, 18));
    assert_eq!(lib.last_sync, Some(5));
    // The stage file is gone once the sync is stored.
    assert!(!dir.join("db.redb.sync").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_stage_of_another_server_is_not_reused() {
    let server = fake_server::FakeServer::start(600);
    let dir = temp("other");
    let storage = Storage::open(&dir.join("db.redb")).unwrap();
    let client = Client::new(&server.url(), "u", "p").unwrap();
    let rt = runtime();
    server.fail_from_song.store(500, Ordering::Relaxed);
    let stage = storage.sync_stage().unwrap();
    assert!(rt.block_on(fetch_all(&client, &stage, "one", 10, |_| {})).is_err());
    drop(stage);
    server.fail_from_song.store(usize::MAX, Ordering::Relaxed);
    server.song_offsets.lock().unwrap().clear();
    let stage = storage.sync_stage().unwrap();
    rt.block_on(fetch_all(&client, &stage, "two", 20, |_| {})).unwrap();
    // Pages of the sync that failed may still arrive, so the order says nothing; one that went on would not ask for the first.
    assert!(server.song_offsets.lock().unwrap().contains(&0), "it starts again from the first page");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_whole_data_can_still_be_had_in_memory() {
    let server = fake_server::FakeServer::start(300);
    let dir = temp("whole");
    let storage = Storage::open(&dir.join("db.redb")).unwrap();
    let client = Client::new(&server.url(), "u", "p").unwrap();
    let stage = storage.sync_stage().unwrap();
    let data = runtime().block_on(fetch_all(&client, &stage, "srv", 1, |_| {})).unwrap().into_data(&stage).unwrap();
    assert_eq!((data.songs.len(), data.albums.len(), data.artists.len()), (300, 25, 4));
    assert_eq!(data.album_created.len(), 25);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_server_that_sends_smaller_pages_is_still_read_to_the_end() {
    let server = fake_server::FakeServer::start(700);
    server.page_most.store(100, Ordering::Relaxed);
    let dir = temp("smallpages");
    let storage = Storage::open(&dir.join("db.redb")).unwrap();
    let client = Client::new(&server.url(), "u", "p").unwrap();
    let stage = storage.sync_stage().unwrap();
    let data = runtime().block_on(fetch_all(&client, &stage, "srv", 1, |_| {})).unwrap().into_data(&stage).unwrap();
    assert_eq!((data.songs.len(), data.albums.len()), (700, 59));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pages_and_playlists_are_asked_for_a_few_at_a_time_and_kept_in_order() {
    let server = fake_server::FakeServer::start(6000);
    server.delay_ms.store(30, Ordering::Relaxed);
    server.playlists.store(9, Ordering::Relaxed);
    let client = Client::new(&server.url(), "u", "p").unwrap();
    let stage = vizamba_storage::stage::SyncStage::in_memory().unwrap();
    let data = runtime().block_on(fetch_all(&client, &stage, "srv", 1, |_| {})).unwrap().into_data(&stage).unwrap();
    // Every song once and in the server's order, and each playlist with its own song.
    assert!(data.songs.iter().enumerate().all(|(i, s)| s.id == format!("s{i}")) && data.songs.len() == 6000);
    assert!(data.playlists.iter().enumerate().all(|(i, p)| p.playlist.id == format!("pl{i}") && p.song_ids == [format!("s{i}")]) && data.playlists.len() == 9);
    let most = server.busy.1.load(Ordering::SeqCst);
    assert!((2..=6).contains(&most), "a few at once, and never a crowd: {most}");
}

#[test]
fn lists_come_packed_and_audio_does_not() {
    let server = fake_server::FakeServer::start(20);
    let client = Client::new(&server.url(), "u", "p").unwrap();
    runtime().block_on(async {
        assert_eq!(client.songs_page(0, 500).await.unwrap().len(), 20);
        let _ = client.open_stream("s1").await;
    });
    let asked = server.encodings.lock().unwrap();
    let of = |m: &str| asked.iter().find(|(name, _)| name == m).map(|(_, e)| e.clone()).unwrap();
    assert!(of("search3").contains("gzip"));
    assert_eq!(of("stream"), "identity", "a song is played and counted as the bytes it is");
}

#[test]
fn a_small_library_takes_only_a_few_waits_for_the_server() {
    // 600 songs in 50 albums: two pages of songs, the second short.
    let server = fake_server::FakeServer::start(600);
    server.delay_ms.store(200, Ordering::Relaxed);
    server.playlists.store(4, Ordering::Relaxed);
    let client = Client::new(&server.url(), "u", "p").unwrap();
    let stage = vizamba_storage::stage::SyncStage::in_memory().unwrap();
    let start = std::time::Instant::now();
    let data = runtime().block_on(fetch_all(&client, &stage, "srv", 1, |_| {})).unwrap().into_data(&stage).unwrap();
    let waits = start.elapsed().as_millis() / 200;
    assert_eq!((data.songs.len(), data.albums.len(), data.playlists.len()), (600, 50, 4));
    assert!(waits <= 5, "{waits} waits one after another");
    // One small call goes first and alone: opening a secure connection is dear on a phone, and what comes after it need not
    // have the server's certificate checked again.
    assert_eq!(server.encodings.lock().unwrap()[0].0, "ping");
}
