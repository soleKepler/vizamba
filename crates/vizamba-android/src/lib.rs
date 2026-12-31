//! The bridge between the Android app (Kotlin) and the shared Rust crates.
//!
//! Phase 1: the audio engine. Kotlin owns the service and the media session; this library owns the engine
//! (`vizamba_audio::Player`, the same decoding, gapless playback and equalizer as the desktop app) and answers a handful of
//! calls: start, play a file, pause, seek and ask where it is.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use jni::objects::{JClass, JObject, JString};
use jni::sys::{jboolean, jlong, jstring};
use jni::JNIEnv;
use vizamba_audio::{smart, CrossfadeMode, Event, Player, ReplayGainMode, Track};

mod activity;
mod artists;
mod discover;
mod fill;
mod mixes;
mod party;
mod plays;
mod radio;
mod session;
mod upkeep;
mod words;
use session::Session;

/// Loudness levelling's target and the gain used until a song's loudness is known (the desktop's).
const LEVEL_TARGET_LUFS: f32 = -14.0;
const LEVEL_UNKNOWN_DB: f32 = -5.0;

/// The engine, once started (one per process).
static PLAYER: Mutex<Option<Player>> = Mutex::new(None);
/// Whether cpal has been given the Android context: it takes it once for the life of the process, and a second time panics
/// (the service can be stopped and started again while the process stays).
static CONTEXT_GIVEN: AtomicBool = AtomicBool::new(false);
/// The server session, once connected.
static SESSION: Mutex<Option<Arc<Session>>> = Mutex::new(None);

/// What the Rust side is: its version (the workspace's, shared with the desktop app) and the crates linked in.
fn describe() -> String {
    format!("Vizamba core {} (audio, core and storage crates linked)", env!("CARGO_PKG_VERSION"))
}

/// Logs to Android's log (`adb logcat -s Vizamba`), and says in it what a panic was before the process ends (a panic cannot
/// cross into Java, so without this the app would just vanish).
fn init_logging() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        #[cfg(target_os = "android")]
        android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Debug).with_tag("Vizamba"));
        log::set_max_level(log::LevelFilter::Info);
        std::panic::set_hook(Box::new(|info| log::error!("panic: {info}")));
    });
}

fn with_player<T>(default: T, f: impl FnOnce(&Player) -> T) -> T {
    match PLAYER.lock() {
        Ok(guard) => guard.as_ref().map_or(default, f),
        Err(_) => default,
    }
}

fn to_jstring(env: &JNIEnv<'_>, text: &str) -> jstring {
    env.new_string(text).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_describe<'local>(env: JNIEnv<'local>, _class: JClass<'local>) -> jstring {
    to_jstring(&env, &describe())
}

/// Start the engine. `context` is the application context (cpal's Android backend asks the system for the output device
/// through it). Returns an empty string when it worked, otherwise the reason it did not.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_start<'local>(env: JNIEnv<'local>, _class: JClass<'local>, context: JObject<'local>) -> jstring {
    init_logging();
    let Ok(mut guard) = PLAYER.lock() else { return to_jstring(&env, "the engine is locked") };
    if guard.is_some() {
        return to_jstring(&env, "");
    }
    if !CONTEXT_GIVEN.load(Ordering::Acquire) {
        let (Ok(vm), Ok(global)) = (env.get_java_vm(), env.new_global_ref(&context)) else {
            return to_jstring(&env, "no Java context");
        };
        // cpal finds the audio devices through these; they must outlive the process, so the reference is leaked on purpose.
        unsafe { ndk_context::initialize_android_context(vm.get_java_vm_pointer().cast(), global.as_obj().as_raw().cast()) };
        std::mem::forget(global);
        CONTEXT_GIVEN.store(true, Ordering::Release);
    }
    match Player::new() {
        Ok(player) => {
            *guard = Some(player);
            to_jstring(&env, "")
        }
        Err(e) => {
            log::error!("the engine did not start: {e:#}");
            to_jstring(&env, &format!("{e:#}"))
        }
    }
}

/// The listening of the play that goes on; it outlives the engine and the session.
static LISTENING: Mutex<Option<plays::Listening>> = Mutex::new(None);

/// Looks at the song that plays, for its count. `play` stays the same for one play, `track` is the engine track that should
/// be on (until it is, the engine still tells of the song before, and nothing is noted). Gives when the play began, in
/// milliseconds since the Unix epoch, once, at the moment it counts; otherwise -1.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_listen<'local>(mut env: JNIEnv<'local>, _class: JClass<'local>, song_id: JString<'local>, play: jlong, track: jlong, playing: jboolean) -> jlong {
    let song = argument(&mut env, &song_id);
    let heard = with_player(None, |p| {
        // The track is asked last: if it is still this one, the two before it are about it.
        let (position, duration) = (p.position(), p.duration());
        (p.current_id() == Some(track as u64)).then_some((position, duration.unwrap_or_default()))
    });
    let (Some((position, duration)), Ok(mut listening)) = (heard, LISTENING.lock()) else { return -1 };
    let at_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
    let look = plays::Look { playing: playing != 0, position, duration, at: std::time::Instant::now(), at_ms };
    listening.get_or_insert_with(Default::default).tick(&song, play as u64, look).unwrap_or(-1)
}

/// A play of a server's song counted. Writes to the disk: call it off the main thread.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_countPlay<'local>(mut env: JNIEnv<'local>, _class: JClass<'local>, song_id: JString<'local>, started_ms: jlong) {
    let song = argument(&mut env, &song_id);
    if let Some(s) = session() {
        s.count_play(&song, started_ms);
    }
}

#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_play<'local>(mut env: JNIEnv<'local>, _class: JClass<'local>, path: JString<'local>, id: jlong, start_ms: jlong, paused: jboolean) {
    let Ok(path) = env.get_string(&path).map(String::from) else { return };
    start_track(Track { id: id as u64, path: PathBuf::from(path) }, start_ms, paused != 0);
}

#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_setPaused<'local>(_env: JNIEnv<'local>, _class: JClass<'local>, paused: jboolean) {
    with_player((), |p| p.set_paused(paused != 0));
}

/// How long the silent pause before the next song still lasts, in milliseconds; -1 when none runs.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_waiting<'local>(_env: JNIEnv<'local>, _class: JClass<'local>) -> jlong {
    with_player(-1, |p| p.waiting().map_or(-1, |left| left.as_millis() as i64))
}

/// Whether the output is stopped, so that this app has no stream among the sounds the phone is playing.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_isResting<'local>(_env: JNIEnv<'local>, _class: JClass<'local>) -> jboolean {
    with_player(false, |p| p.is_resting()) as jboolean
}

/// Stop the output while there is nothing to play (the engine decides whether it has been long enough).
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_rest<'local>(_env: JNIEnv<'local>, _class: JClass<'local>) {
    with_player((), |p| p.rest());
}

#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_seek<'local>(_env: JNIEnv<'local>, _class: JClass<'local>, ms: jlong) {
    with_player((), |p| p.seek(Duration::from_millis(ms.max(0) as u64)));
}

#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_position<'local>(_env: JNIEnv<'local>, _class: JClass<'local>) -> jlong {
    with_player(0, |p| p.position().as_millis() as jlong)
}

/// The length of the current track in milliseconds, 0 when unknown.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_duration<'local>(_env: JNIEnv<'local>, _class: JClass<'local>) -> jlong {
    with_player(0, |p| p.duration().map_or(0, |d| d.as_millis() as jlong))
}

#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_isPaused<'local>(_env: JNIEnv<'local>, _class: JClass<'local>) -> jboolean {
    with_player(false, |p| p.is_paused()) as jboolean
}

/// What the engine says happened since the last call, one event per line: `changed:<id>` (a track became audible),
/// `finished` (everything queued played out), `failed:<id>:<reason>` (a track could not be opened) and
/// `cut:<id>:<refetch>:<reason>` (a track stopped before its end; `1`: its cached copy was thrown away to be fetched again).
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_poll<'local>(env: JNIEnv<'local>, _class: JClass<'local>) -> jstring {
    let text = with_player(String::new(), |p| {
        let mut lines = Vec::new();
        for event in p.poll_events() {
            lines.push(match event {
                Event::Finished => "finished".to_string(),
                Event::OpenFailed { id, reason } => format!("failed:{id}:{}", reason.replace('\n', " ")),
                Event::TrackChanged { id } => format!("changed:{id}"),
                Event::CutShort { id, path, reason } => {
                    let gone = session().is_some_and(|s| s.discard_broken(&path));
                    format!("cut:{id}:{}:{}", u8::from(gone), reason.replace('\n', " "))
                }
            });
        }
        lines.join("\n")
    });
    to_jstring(&env, &text)
}

/// Whether the output the engine plays on has gone: Android closes it when the sound moves (a call takes it to the earpiece,
/// headphones go in or out), and an engine whose output closed never plays again.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_outputLost<'local>(_env: JNIEnv<'local>, _class: JClass<'local>) -> jboolean {
    with_player(false, |p| p.device_lost()) as jboolean
}

/// Replace an engine whose output has gone, or that the user moved to another output, with one on `output` (empty: the
/// system's) or the one that is there now. It has no song yet: the caller gives it
/// one. Empty string = done, else the reason (the old engine stays, so it can be tried again).
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_reopenOutput<'local>(mut env: JNIEnv<'local>, _class: JClass<'local>, output: JString<'local>) -> jstring {
    // The output the user chose (`aaudio:<number>`), or empty for the system's.
    let output = env.get_string(&output).map(String::from).unwrap_or_default();
    let Ok(mut guard) = PLAYER.lock() else { return to_jstring(&env, "the engine is locked") };
    if guard.is_none() {
        return to_jstring(&env, "the engine is not running");
    }
    match Player::new_on(Some(output.as_str()).filter(|o| !o.is_empty())) {
        Ok(player) => {
            let old = guard.replace(player);
            // Dropping the old one waits for its decoder, which may be in a slow read: not on the caller's thread.
            std::thread::spawn(move || drop(old));
            to_jstring(&env, "")
        }
        Err(e) => to_jstring(&env, &format!("{e:#}")),
    }
}

/// How songs join: an overlap or a fade out and in of `join_ms`, and a silent pause of `gap_ms` between them.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_setJoins<'local>(_env: JNIEnv<'local>, _class: JClass<'local>, join_ms: jlong, fade_out_in: jboolean, gap_ms: jlong) {
    with_player((), |p| {
        let mode = if fade_out_in != 0 { CrossfadeMode::FadeOutIn } else { CrossfadeMode::Overlap };
        p.set_crossfade(Duration::from_millis(join_ms.max(0) as u64), mode);
        p.set_gap(Duration::from_millis(gap_ms.max(0) as u64));
    });
}

/// Loudness levelling as the desktop does it: 0 by track, 1 by album, 2 off, with the user's preamp in dB.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_setLevelling<'local>(_env: JNIEnv<'local>, _class: JClass<'local>, mode: jni::sys::jint, preamp_db: jni::sys::jfloat) {
    let mode = match mode {
        0 => ReplayGainMode::Track,
        1 => ReplayGainMode::Album,
        _ => ReplayGainMode::Off,
    };
    with_player((), |p| {
        p.set_replay_gain(mode, LEVEL_TARGET_LUFS - vizamba_audio::REFERENCE_LUFS + preamp_db);
        p.set_replay_gain_unknown(LEVEL_UNKNOWN_DB);
    });
}

/// The quality asked for: playing (on the network in use) and kept songs, in kbit/s (0: the original), and MP3 or Opus.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_setQuality<'local>(_env: JNIEnv<'local>, _class: JClass<'local>, stream_kbps: jni::sys::jint, kept_kbps: jni::sys::jint, mp3: jboolean) {
    vizamba_core::download::set_quality(stream_kbps.max(0) as u32, kept_kbps.max(0) as u32, mp3 != 0);
}

/// The playing track and the one after it (their library songs; empty for a file on the phone): hands the engine their measured
/// loudness and, with smart fade overlapping at most `most_ms` (0: off), the join between them. Songs not measured yet are
/// measured, so it is called again now and then.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_join<'local>(mut env: JNIEnv<'local>, _class: JClass<'local>, track: jlong, song: JString<'local>, next_track: jlong, next_song: JString<'local>, most_ms: jlong) {
    let (song, next_song) = (argument(&mut env, &song), argument(&mut env, &next_song));
    let Some(s) = session() else { return };
    let look = |id: u64, song: &str| {
        if song.is_empty() {
            return None;
        }
        let (loudness, edges) = s.measured(song);
        if let Some((lufs, peak)) = loudness {
            with_player((), |p| p.set_measured_loudness(id, lufs, peak));
        }
        edges
    };
    let (now, then) = (look(track as u64, &song), look(next_track as u64, &next_song));
    let blend = match (now, then) {
        (Some(out), Some(inc)) if most_ms > 0 && next_track != track => Some(smart::blend(out, inc, most_ms as u32, s.run_on(&song, &next_song)).unwrap_or(smart::Blend { fade_ms: 0, cut_ms: 0 })),
        _ => None,
    };
    with_player((), |p| p.set_blend(track as u64, blend));
}

/// Measures a file of the phone (its loudness, and smart fade's measure of it) from `path`, which the caller keeps open until
/// this returns. It blocks while it listens, and does nothing for a song measured before.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_measureLocal<'local>(mut env: JNIEnv<'local>, _class: JClass<'local>, song_id: JString<'local>, path: JString<'local>) {
    let (song, path) = (argument(&mut env, &song_id), argument(&mut env, &path));
    if let Some(s) = session() {
        s.measure_local(&song, std::path::Path::new(&path));
    }
}

/// The folder songs are kept in: `moving` 0 only says so (before connecting), 1 moves everything there, 2 only kept songs.
/// Empty string = done, else the reason.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_setSongDir<'local>(mut env: JNIEnv<'local>, _class: JClass<'local>, path: JString<'local>, moving: jni::sys::jint) -> jstring {
    let path = argument(&mut env, &path);
    let chosen = (!path.is_empty()).then(|| PathBuf::from(&path));
    if let (Some(s), Some(to)) = (session(), &chosen) {
        if let Err(e) = s.set_song_dir(to, moving) {
            return to_jstring(&env, &e);
        }
    }
    if let Ok(mut d) = session::CHOSEN_DIR.lock() {
        *d = chosen;
    }
    to_jstring(&env, "")
}

/// Fetch songs before they are played (library ids, one a line), in order, while those there take less than `room_mb`.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_loadAhead<'local>(mut env: JNIEnv<'local>, _class: JClass<'local>, song_ids: JString<'local>, room_mb: jlong) {
    let songs = argument(&mut env, &song_ids);
    let Some(s) = session() else { return };
    let room = (room_mb.max(0) as u64) * 1_048_576;
    let mut used = 0u64;
    for song in songs.lines().filter(|l| !l.is_empty()) {
        if used >= room {
            break;
        }
        // The file is only just asked for: what the library says it weighs is what counts.
        let size = s.lib().song(song).and_then(|x| x.size);
        if size.is_some_and(|n| used.saturating_add(n) > room) {
            break;
        }
        if let Ok(path) = s.song_path(song) {
            used = used.saturating_add(size.unwrap_or_else(|| std::fs::metadata(path).map_or(0, |m| m.len())));
        }
    }
}

/// Offline files and Advanced: `call` names it, `args` is JSON, the answer is JSON. "redact" (args: the text) takes secrets
/// out of a log, "detailed" ("1" or "0") sets how much is logged; the others need a server session. Blocks.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_upkeep<'local>(mut env: JNIEnv<'local>, _class: JClass<'local>, call: JString<'local>, args: JString<'local>) -> jstring {
    let (call, args) = (argument(&mut env, &call), argument(&mut env, &args));
    let answer = match call.as_str() {
        "redact" => return to_jstring(&env, &vizamba_core::redact::redact(&args)),
        "detailed" => {
            log::set_max_level(if args == "1" { log::LevelFilter::Debug } else { log::LevelFilter::Info });
            serde_json::Value::Null
        }
        _ => match session() {
            Some(s) => s.upkeep(&call, &serde_json::from_str(&args).unwrap_or(serde_json::Value::Null)),
            None => serde_json::Value::Null,
        },
    };
    to_jstring(&env, &answer.to_string())
}

/// Stop the engine and free the audio device.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_release<'local>(_env: JNIEnv<'local>, _class: JClass<'local>) {
    if let Ok(mut guard) = PLAYER.lock() {
        *guard = None;
    }
    // The player that comes next numbers its plays from the start again: none of them is the one counted here.
    if let Ok(mut listening) = LISTENING.lock() {
        *listening = None;
    }
}

/// Hand the verifier the Android context, once, before any https call: without it the first secure connection panics (and the
/// panic ends the app). It then uses the phone's own trust store, so private certificate authorities installed on the phone work.
#[cfg(target_os = "android")]
mod tls {
    use jni22::errors::ThrowRuntimeExAndDefault;
    use jni22::objects::{JClass, JObject};
    use jni22::EnvUnowned;

    #[no_mangle]
    pub extern "system" fn Java_com_vizamba_app_Native_initTls<'caller>(mut unowned_env: EnvUnowned<'caller>, _class: JClass<'caller>, context: JObject<'caller>) {
        unowned_env.with_env(|env| rustls_platform_verifier::android::init_with_env(env, context)).resolve::<ThrowRuntimeExAndDefault>();
    }
}

fn session() -> Option<Arc<Session>> {
    SESSION.lock().ok().and_then(|s| s.clone())
}

fn argument(env: &mut JNIEnv<'_>, s: &JString<'_>) -> String {
    env.get_string(s).map(String::from).unwrap_or_default()
}

/// One login at a time, so that each builds on the session before it. Only those who make a session wait for it.
static REPLACING: Mutex<()> = Mutex::new(());

/// Puts the session `open` makes in the place of the one in use, which stays if it cannot be made. It shares the database of the
/// old one, which is then retired. Empty string = it worked, else the reason. `open` may wait on the server: [`SESSION`] is not
/// held meanwhile, because the app's main thread asks for the session.
fn replace_session(open: impl FnOnce(Option<&Session>) -> Result<Session, String>) -> String {
    let _one = REPLACING.lock().unwrap_or_else(|p| p.into_inner());
    let previous = session();
    match open(previous.as_deref()) {
        Ok(s) => {
            // First, so that the old one has stopped before the new one starts on the same files.
            if let Some(old) = &previous {
                old.retire();
            }
            s.gather_lyrics();
            let Ok(mut guard) = SESSION.lock() else { return "the session is locked".into() };
            *guard = Some(Arc::new(s));
            String::new()
        }
        Err(e) => e,
    }
}

/// Log in to the server and open the local library in `data_dir`. `verify` also asks the server (a new login); without it only
/// the local library is opened, which is instant. `include` lists the phone's own music beside the server's. Empty string = it
/// worked, else the reason.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_connect<'local>(mut env: JNIEnv<'local>, _class: JClass<'local>, url: JString<'local>, user: JString<'local>, password: JString<'local>, kind: JString<'local>, data_dir: JString<'local>, verify: jboolean, include: jboolean) -> jstring {
    init_logging();
    let (url, user, password, kind, dir) = (argument(&mut env, &url), argument(&mut env, &user), argument(&mut env, &password), argument(&mut env, &kind), argument(&mut env, &data_dir));
    let result = replace_session(|previous| Session::connect_kind(&kind, &url, &user, &password, std::path::Path::new(&dir), previous, verify != 0, include != 0));
    to_jstring(&env, &result)
}

/// The kind of server the session talks to: "subsonic", "jellyfin", or "" without a server.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_serverKind<'local>(env: JNIEnv<'local>, _class: JClass<'local>) -> jstring {
    to_jstring(&env, &session().map(|s| s.server_kind().to_string()).unwrap_or_default())
}

/// Open the library without a server: the music files on the phone. `forget_server` removes a stored copy of a server's library.
/// Empty string = it worked, else the reason.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_openLocal<'local>(mut env: JNIEnv<'local>, _class: JClass<'local>, data_dir: JString<'local>, forget_server: jboolean, include: jboolean) -> jstring {
    init_logging();
    let dir = argument(&mut env, &data_dir);
    let result = replace_session(|previous| Session::local(std::path::Path::new(&dir), previous, forget_server != 0, include != 0));
    to_jstring(&env, &result)
}

/// Read the library from the server. Empty string = it worked, else the reason. Blocks: call it off the main thread.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_sync<'local>(env: JNIEnv<'local>, _class: JClass<'local>) -> jstring {
    let result = session().map_or_else(|| "not connected".to_string(), |s| s.sync().err().unwrap_or_default());
    to_jstring(&env, &result)
}

/// How far a sync is, in words ("" when none runs).
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_syncStatus<'local>(env: JNIEnv<'local>, _class: JClass<'local>) -> jstring {
    to_jstring(&env, &session().map(|s| s.status()).unwrap_or_default())
}

/// A question about the library; the answer is JSON. `kind` is one of: counts, favourites, artists, artist, albums, songs, playlists,
/// playlist, artistAlbums, album, search, cover. `arg` is an id or a search, `offset` and `limit` page a long list.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_query<'local>(mut env: JNIEnv<'local>, _class: JClass<'local>, kind: JString<'local>, arg: JString<'local>, offset: jlong, limit: jlong) -> jstring {
    let (kind, arg) = (argument(&mut env, &kind), argument(&mut env, &arg));
    let (offset, limit) = (offset.max(0) as usize, limit.max(0) as usize);
    if kind == "eqPresets" {
        let presets: Vec<serde_json::Value> = vizamba_audio::eq::PRESETS.iter().map(|(name, gains)| serde_json::json!({ "name": name, "gains": gains })).collect();
        return to_jstring(&env, &serde_json::Value::Array(presets).to_string());
    }
    let Some(s) = session() else { return to_jstring(&env, "null") };
    let value = match kind.as_str() {
        "counts" => s.counts(),
        "favourites" => s.favourites(),
        "covers" => s.cover_ids(),
        "offline" => s.offline_list(),
        "offlineIds" => s.offline_ids(),
        "cacheSize" => serde_json::Value::from(s.cache_size()),
        // `offset`: 1 when LRCLIB may be asked too, 2 when lyrics saved ahead come first.
        "lyrics" => s.lyrics(&arg, offset & 1 != 0, offset & 2 != 0),
        "artists" => s.artists(offset, limit),
        "albums" => s.albums(offset, limit),
        "songs" => s.songs(offset, limit),
        "frequentAlbums" => s.album_list("frequent", limit as u32),
        "newestAlbums" => s.album_list("newest", limit as u32),
        "randomAlbums" => s.album_list("random", limit as u32),
        "artist" => s.artist(&arg),
        "songInfo" => s.song_info(&arg),
        "playlists" => s.playlists(),
        // Radio and share links (`discover.rs`): `arg` holds what to ask, split by new lines.
        "similar" | "shareCreate" | "shareDelete" => s.discover_call(&kind, &arg),
        // The server's internet radio stations (`radio.rs`).
        "radioStations" => s.radio_stations(),
        "playlist" => s.playlist_songs(&arg),
        "artistAlbums" => s.artist_albums(&arg),
        "artistSongs" => s.artist_songs(&arg),
        "album" => s.album(&arg),
        "search" => s.search(&arg),
        "lyricsSearch" => s.lyrics_search(&arg),
        "lyricsStatus" => s.lyrics_status(),
        // The filling (`fill.rs`): `arg` is a JSON object where one is needed.
        "fillNext" => s.fill_next(&serde_json::from_str(&arg).unwrap_or_default()),
        "fillStart" => serde_json::Value::Bool(s.fill_start(&serde_json::from_str(&arg).unwrap_or_default())),
        "fillAsked" => {
            s.fill_asked(offset == 1);
            serde_json::Value::Null
        }
        "fillStop" => {
            s.fill_stop();
            serde_json::Value::Null
        }
        "fillStatus" => s.fill_status(),
        "fillLacking" => serde_json::Value::from(s.fill_lacking()),
        "lyricsState" => s.lyrics_state(&arg),
        // `offset` is 1 when pictures may be fetched now.
        "artistPicture" => s.artist_picture(&arg, offset == 1),
        "artistBackdrop" => s.artist_backdrop(&arg, offset == 1),
        "artistAbout" => s.artist_about(&arg),
        // The artist's id, a new line and the user's languages; `offset` says which sources to ask.
        "artistLookup" => {
            let (id, languages) = arg.split_once('\n').unwrap_or((arg.as_str(), ""));
            s.artist_lookup(id, offset as u64, languages)
        }
        "lyricsRemove" => s.lyrics_remove(&arg),
        "lyricsBack" => s.lyrics_bring_back(&arg),
        // A song handed over by another device: make sure it can be played here.
        "learnSong" => serde_json::Value::Bool(s.learn_song(&arg)),
        // `offset` is 1 to list the phone's own music beside the server's.
        "include" => serde_json::Value::String(s.set_include(offset == 1).err().unwrap_or_default()),
        // `arg` is what a scan of the chosen folder found; the answer is how many files.
        "localScan" => serde_json::from_str(&arg).ok().and_then(|files| s.local_scan(files).ok()).map_or(serde_json::Value::Null, serde_json::Value::from),
        "localSongs" => s.local_songs(),
        "localKey" => s.local_key(&arg),
        // Playlists kept on this phone: `arg` is the playlist's id and the song's (for a new one the song's id and the name),
        // split by a new line. The answer is what was done, or `{"error": reason}`.
        "playlistNew" | "playlistAdd" | "playlistRemove" | "playlistDelete" => {
            let (first, second) = arg.split_once('\n').unwrap_or((arg.as_str(), ""));
            let done = match kind.as_str() {
                "playlistNew" => s.playlist_new(first, second).map(|id| serde_json::json!({ "id": id })),
                "playlistAdd" => s.playlist_add(first, second).map(|added| serde_json::json!({ "added": added })),
                "playlistRemove" => s.playlist_remove(first, second).map(|()| serde_json::json!({})),
                _ => s.playlist_delete(first).map(|()| serde_json::json!({})),
            };
            done.unwrap_or_else(|reason| serde_json::json!({ "error": reason }))
        }
        // `offset` is 1 to gather lyrics for search, 0 to stop.
        "lyricsGather" => {
            s.set_lyrics_gathering(offset == 1);
            serde_json::Value::Null
        }
        "cover" => serde_json::Value::String(s.cover_url(&arg, limit as u32)),
        _ => serde_json::Value::Null,
    };
    to_jstring(&env, &value.to_string())
}

/// Starts `track` `ms` into it, playing or paused, in one step: a seek sent right after a start could still reach the track before.
fn start_track(track: Track, ms: i64, paused: bool) {
    with_player((), |p| {
        p.set_paused(paused);
        if ms > 0 {
            p.play_from(track, Duration::from_millis(ms as u64));
        } else {
            p.play(track);
        }
    });
}

/// Play a song of the library as track `id`: it is downloaded to the phone's cache and played while it arrives. Empty string =
/// started, else the reason.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_playSong<'local>(mut env: JNIEnv<'local>, _class: JClass<'local>, song_id: JString<'local>, id: jlong, start_ms: jlong, paused: jboolean) -> jstring {
    let song = argument(&mut env, &song_id);
    let Some(s) = session() else { return to_jstring(&env, "not connected") };
    match s.song_path(&song) {
        Ok(path) => {
            start_track(Track { id: id as u64, path }, start_ms, paused != 0);
            to_jstring(&env, "")
        }
        Err(e) => to_jstring(&env, &e),
    }
}

/// Internet radio (`radio.rs`): start fetching the station at `url`. The answer is the path to play it from (as for a file), or
/// an empty string when the address is not a web address.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_radioOpen<'local>(mut env: JNIEnv<'local>, _class: JClass<'local>, url: JString<'local>) -> jstring {
    let url = argument(&mut env, &url);
    to_jstring(&env, &radio::open(&url))
}

/// The title line the station on air sends now ("Artist" and "Title" on two lines, or the title alone); empty when it sends none.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_radioTitle<'local>(env: JNIEnv<'local>, _class: JClass<'local>) -> jstring {
    to_jstring(&env, &radio::title())
}

/// Can the server at `url` be reached? Pings it with this login (not kept) and answers JSON: see `radio::reach_json`. Blocks: call it
/// off the main thread.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_reachTest<'local>(mut env: JNIEnv<'local>, _class: JClass<'local>, url: JString<'local>, user: JString<'local>, password: JString<'local>) -> jstring {
    let (url, user, password) = (argument(&mut env, &url), argument(&mut env, &user), argument(&mut env, &password));
    to_jstring(&env, &radio::reach_test(&url, &user, &password).to_string())
}

/// Let the station on air go.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_radioStop<'local>(_env: JNIEnv<'local>, _class: JClass<'local>) {
    radio::stop();
}

/// The track that follows the current one, started gaplessly when it ends (an empty `song_id` clears it). Its download starts now.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_queueNext<'local>(mut env: JNIEnv<'local>, _class: JClass<'local>, song_id: JString<'local>, id: jlong) -> jstring {
    let song = argument(&mut env, &song_id);
    if song.is_empty() {
        with_player((), |p| p.queue_next(None));
        return to_jstring(&env, "");
    }
    let Some(s) = session() else { return to_jstring(&env, "not connected") };
    match s.song_path(&song) {
        Ok(path) => {
            with_player((), |p| p.queue_next(Some(Track { id: id as u64, path })));
            to_jstring(&env, "")
        }
        Err(e) => to_jstring(&env, &e),
    }
}

/// Keeps an album, playlist or song for offline listening (`kind` is `album`, `playlist` or `song`) and starts downloading it.
/// Empty string = done, else the reason.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_keepOffline<'local>(mut env: JNIEnv<'local>, _class: JClass<'local>, kind: JString<'local>, id: JString<'local>) -> jstring {
    let (kind, id) = (argument(&mut env, &kind), argument(&mut env, &id));
    let result = session().map_or_else(|| "not connected".to_string(), |s| s.keep(&kind, &id).err().unwrap_or_default());
    to_jstring(&env, &result)
}

/// Lets a kept item go (its id as listed by the `offline` query, e.g. `album:<id>`).
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_releaseOffline<'local>(mut env: JNIEnv<'local>, _class: JClass<'local>, id: JString<'local>) -> jstring {
    let id = argument(&mut env, &id);
    let result = session().map_or_else(|| "not connected".to_string(), |s| s.release(&id).err().unwrap_or_default());
    to_jstring(&env, &result)
}

/// Cache settings and actions: `limit` sets the most the song cache may hold (bytes), `clear` empties what is not kept, `resume`
/// takes up unfinished offline downloads.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_cache<'local>(mut env: JNIEnv<'local>, _class: JClass<'local>, action: JString<'local>, value: jlong) {
    cache(&argument(&mut env, &action), value);
}

fn cache(action: &str, value: i64) {
    // `value` 1 holds offline downloads back (mobile data with Wi-Fi only, "Pause all"), 0 lets them go on. The app says so
    // from its start, so it is taken without a session too.
    if action == "hold" {
        if session::hold_offline(value != 0) {
            if let Some(s) = session() {
                s.resume_offline();
            }
        }
        return;
    }
    // These two are told as the app starts too, so they are remembered without a session.
    match action {
        "atOnce" => {
            session::choose_at_once(value.max(1) as usize);
        }
        "limit" => session::choose_cache_limit(value.max(0) as u64),
        _ => {}
    }
    let Some(s) = session() else { return };
    match action {
        "limit" => s.set_cache_limit(value.max(0) as u64),
        "clear" => s.clear_cache(),
        "resume" => s.resume_offline(),
        "atOnce" => s.set_at_once(value.max(1) as usize),
        _ => {}
    }
}

/// A file (by its path, e.g. `/proc/self/fd/<n>` of a file the user picked) as the track that follows the current one.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_queueNextPath<'local>(mut env: JNIEnv<'local>, _class: JClass<'local>, path: JString<'local>, id: jlong) {
    let path = argument(&mut env, &path);
    with_player((), |p| p.queue_next(Some(Track { id: id as u64, path: PathBuf::from(path) })));
}

/// The equalizer: on or off, and the gain in dB of each of the ten bands.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_setEqualizer<'local>(env: JNIEnv<'local>, _class: JClass<'local>, on: jboolean, gains: jni::objects::JFloatArray<'local>) {
    let mut values = [0f32; vizamba_audio::eq::BANDS];
    let _ = env.get_float_array_region(&gains, 0, &mut values);
    for v in values.iter_mut() {
        *v = v.clamp(-vizamba_audio::eq::MAX_DB, vizamba_audio::eq::MAX_DB);
    }
    with_player((), |p| p.set_equalizer(on != 0, &values));
}

/// What the visualizer draws now: `kind` 1 the wave (160 points, -1 to 1), any other the 40 bands (0 to 1 each) that every other way draws.
/// The accent a cover gives, from its pixels (`Bitmap.getPixels`, ARGB): `0xFFRRGGBB`, or 0 when there is none.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_accent<'local>(env: JNIEnv<'local>, _class: JClass<'local>, pixels: jni::objects::JIntArray<'local>, width: jni::sys::jint, height: jni::sys::jint) -> jni::sys::jint {
    let Ok(len) = env.get_array_length(&pixels) else { return 0 };
    let mut argb = vec![0i32; usize::try_from(len).unwrap_or(0)];
    if env.get_int_array_region(&pixels, 0, &mut argb).is_err() {
        return 0;
    }
    let argb: Vec<u32> = argb.into_iter().map(|p| p as u32).collect();
    let (width, height) = (u32::try_from(width).unwrap_or(0), u32::try_from(height).unwrap_or(0));
    let Some(hsl) = vizamba_core::accent::of_argb(&argb, width, height) else { return 0 };
    let [r, g, b] = vizamba_core::accent::hsl_to_rgb(hsl).map(|c| (c * 255.0).round().clamp(0.0, 255.0) as u32);
    (0xFF00_0000 | r << 16 | g << 8 | b) as jni::sys::jint
}

#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_visualizer<'local>(env: JNIEnv<'local>, _class: JClass<'local>, kind: jni::sys::jint) -> jni::sys::jfloatArray {
    use vizamba_audio::visualizer as v;
    let values = with_player(Vec::new(), |p| {
        let mut samples = vec![0.0f32; v::FFT_LEN];
        p.scope(&mut samples);
        if kind == 1 { v::wave(&samples) } else { v::spectrum(&samples, p.device_rate as f32) }
    });
    match env.new_float_array(values.len() as i32) {
        Ok(array) => {
            let _ = env.set_float_array_region(&array, 0, &values);
            array.into_raw()
        }
        Err(_) => std::ptr::null_mut(),
    }
}

/// The output volume, 0 to 1 (the sleep timer fades it out).
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_setVolume<'local>(_env: JNIEnv<'local>, _class: JClass<'local>, volume: jni::sys::jfloat) {
    with_player((), |p| p.set_volume(volume));
}

/// A call to the Activity service: `call` names it, `args` is a JSON object, the answer is JSON (`null` when there is nothing
/// to say) or `ERR:` and the reason. `connect` (args `{address}`) signs in; `off` drops it. Blocks: call off the main thread.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_activity<'local>(mut env: JNIEnv<'local>, _class: JClass<'local>, call: JString<'local>, args: JString<'local>) -> jstring {
    let (call, args) = (argument(&mut env, &call), argument(&mut env, &args));
    let args: serde_json::Value = serde_json::from_str(&args).unwrap_or(serde_json::Value::Null);
    // Signing a computer in from this phone (a code the computer shows): needs no Activity sign-in of its own.
    if call == "pairCheck" || call == "pairSend" {
        let text = |k: &str| args.get(k).and_then(|v| v.as_str()).unwrap_or_default().to_string();
        let result = (|| -> Result<serde_json::Value, String> {
            let link = vizamba_core::pairing::parse_link(&text("link")).ok_or_else(|| words::BAD_CODE.to_string())?;
            if call == "pairCheck" {
                return Ok(serde_json::json!({ "service": link.service }));
            }
            let login = vizamba_core::pairing::Login { server: text("server"), user: text("user"), password: text("password"), activity: Some(text("activity")).filter(|a| !a.is_empty()) };
            let client = vizamba_core::activity::ActivityClient::new(&link.service).map_err(|e| e.to_string())?;
            runtime().block_on(async {
                if !client.supports_pairing().await.map_err(|e| e.to_string())? {
                    return Err(words::TOO_OLD_TO_PAIR.to_string());
                }
                client.pair_put(&link.id, link.seal(&login)).await.map_err(|e| e.to_string())
            })?;
            Ok(serde_json::Value::Null)
        })();
        return match result {
            Ok(v) => to_jstring(&env, &v.to_string()),
            Err(e) => to_jstring(&env, &failed(&call, &e)),
        };
    }
    let Some(s) = session() else { return to_jstring(&env, &format!("ERR:{}", words::NOT_CONNECTED)) };
    if is_party_engine_call(&call) {
        let copy = s.activity_copy();
        drop(s);
        return match party::handle(copy, &call, &args) {
            Ok(v) => to_jstring(&env, &v.to_string()),
            Err(e) => to_jstring(&env, &failed(&call, &e)),
        };
    }
    // The wait for another device lasts up to 25 s: it must not hold the session, which a sync or a new login takes over.
    if call == "inbox" {
        let copy = s.activity_copy();
        drop(s);
        let id = args.get("id").and_then(|v| v.as_str()).unwrap_or_default().to_string();
        let wait = args.get("wait").and_then(|v| v.as_u64()).unwrap_or(0);
        let result = copy.ok_or_else(|| "the activity service is not set up".to_string()).and_then(|c| runtime().block_on(c.inbox(&id, wait)).map_err(|e| e.to_string()));
        return match result {
            Ok(command) => to_jstring(&env, &serde_json::to_string(&command).unwrap_or_else(|_| "null".to_string())),
            Err(e) => to_jstring(&env, &failed(&call, &e)),
        };
    }
    // Mixes read the whole library: on a client of their own, so presence, chat and the party do not wait.
    if call.starts_with("mixes") {
        return match s.mixes_call(&call, &args) {
            Ok(v) => to_jstring(&env, &v.to_string()),
            Err(e) => to_jstring(&env, &failed(&call, &e)),
        };
    }
    let result = match call.as_str() {
        "connect" => s.activity_connect(args.get("address").and_then(|v| v.as_str()).unwrap_or_default()).map(|_| serde_json::Value::Null),
        "off" => {
            s.activity_off();
            Ok(serde_json::Value::Null)
        }
        other => s.activity_call(other, &args),
    };
    match result {
        Ok(v) => to_jstring(&env, &v.to_string()),
        Err(e) => to_jstring(&env, &failed(&call, &e)),
    }
}

/// A failed Activity service call, as the app gets it.
fn failed(call: &str, error: &str) -> String {
    log::warn!("activity {call}: {error}");
    format!("ERR:{}", words::service(error))
}

fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
    RT.get_or_init(|| tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().expect("a runtime"))
}

/// How far the update that is being downloaded is (read by `Native.update("progress", ...)` while `download` blocks).
fn update_progress() -> &'static vizamba_core::update::Progress {
    static PROGRESS: std::sync::OnceLock<vizamba_core::update::Progress> = std::sync::OnceLock::new();
    PROGRESS.get_or_init(vizamba_core::update::Progress::new)
}

/// App updates from the public releases (the same signed files and checks as the desktop app). `check` (args
/// `{current, dir}`) answers `null` or the release that is newer; `download` (args `{release, current, dir}`) fetches it, checks its
/// signature against the pinned key and answers its path; `progress` (no args) answers `{done, total, rate}` of the download
/// that runs now (bytes, bytes a second, smoothed), at once. `ERR:` and the reason when it fails. Blocks: call off the main thread.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_update<'local>(mut env: JNIEnv<'local>, _class: JClass<'local>, action: JString<'local>, args: JString<'local>) -> jstring {
    use vizamba_core::update;
    init_logging();
    let (action, args) = (argument(&mut env, &action), argument(&mut env, &args));
    let args: serde_json::Value = serde_json::from_str(&args).unwrap_or(serde_json::Value::Null);
    let text = |k: &str| args.get(k).and_then(|v| v.as_str()).unwrap_or_default().to_string();
    if action == "progress" {
        let seen = update_progress().snapshot();
        return to_jstring(&env, &serde_json::json!({ "done": seen.done, "total": seen.total, "rate": seen.rate }).to_string());
    }
    let (current, dir) = (text("current"), std::path::PathBuf::from(text("dir")));
    let _ = std::fs::create_dir_all(&dir);
    let result: Result<serde_json::Value, String> = runtime().block_on(async {
        let client = update::client();
        match action.as_str() {
            "check" => {
                let found = update::check(&client, "soleKepler/vizamba", &current, update::Platform::AndroidApk, &dir.join("check.json")).await.map_err(words::update)?;
                Ok(found.map_or(serde_json::Value::Null, |r| serde_json::json!({ "version": r.version, "notes": r.notes, "fileName": r.file_name, "fileUrl": r.file_url, "signatureUrl": r.signature_url })))
            }
            "download" => {
                let r = args.get("release").cloned().unwrap_or_default();
                let field = |k: &str| r.get(k).and_then(|v| v.as_str()).unwrap_or_default().to_string();
                let release = update::Release { version: field("version"), notes: field("notes"), file_name: field("fileName"), file_url: field("fileUrl"), signature_url: field("signatureUrl") };
                let dest = dir.join(&release.file_name);
                update::download_tracked(&client, &release, &dest, &current, update_progress()).await.map_err(words::update)?;
                update::verify_file(&release, &dest, &current).map_err(words::update)?;
                Ok(serde_json::Value::String(dest.to_string_lossy().to_string()))
            }
            _ => Err("unknown action".to_string()),
        }
    });
    match result {
        Ok(v) => to_jstring(&env, &v.to_string()),
        Err(e) => to_jstring(&env, &format!("ERR:{e}")),
    }
}

/// Mark a song as a favourite (or not) on the server and in the local library. Blocks: call it off the main thread. Empty
/// string = done, else the reason.
#[no_mangle]
pub extern "system" fn Java_com_vizamba_app_Native_star<'local>(mut env: JNIEnv<'local>, _class: JClass<'local>, song_id: JString<'local>, on: jboolean) -> jstring {
    let song = argument(&mut env, &song_id);
    let result = session().map_or_else(|| "not connected".to_string(), |s| s.star(&song, on != 0).err().unwrap_or_default());
    to_jstring(&env, &result)
}

fn is_party_engine_call(call: &str) -> bool {
    matches!(call, "partyReset" | "partySupported" | "partyClock" | "partyWait" | "partyPauseHere" | "partyStep" | "partyInfo" | "partyLevel" | "partySuggestionAccept" | "partyReject" | "partyClear" | "partyCollect" | "partyRestore" | "partyNews")
}

#[cfg(test)]
mod tests {
    #[test]
    fn it_names_the_shared_version() {
        assert!(super::describe().contains(env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn answering_an_invitation_reaches_the_service_not_the_party_engine() {
        for call in ["party", "partyInvite", "partyAccept", "partyDecline", "partyLeave", "partyMakeDj", "partyRemove"] {
            assert!(!super::is_party_engine_call(call), "{call}");
        }
    }

    #[test]
    fn calls_before_the_engine_starts_do_nothing() {
        assert_eq!(super::with_player(7, |_| 1), 7);
    }
}

#[cfg(test)]
mod session_swap_tests {
    use super::*;

    /// The app's main thread asks for the session: a login that waits for its server must not hold it up.
    #[test]
    fn the_session_can_be_read_while_a_login_is_still_being_made() {
        let (answer, wait) = std::sync::mpsc::channel();
        let told = replace_session(|_| {
            std::thread::spawn(move || {
                let _ = session();
                let _ = answer.send(());
            });
            wait.recv_timeout(std::time::Duration::from_secs(2)).map_err(|_| "the session was held".to_string())?;
            Err("no server".into())
        });
        assert_eq!(told, "no server");
    }
}
