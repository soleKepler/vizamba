//! A small, made-up OpenSubsonic server for trying Vizamba and for taking its screenshots.
//!
//! ```text
//! cargo run -p vizamba-app --example demo_server            # http://127.0.0.1:4533, any user and password
//! cargo run -p vizamba-app --example demo_server -- 4600    # another port
//! ```
//!
//! Everything is invented: the artists, albums and songs, their lyrics and biographies, the cover pictures (drawn
//! by this program) and the music (a few seconds of synthesised chords per song at the real length). Nothing in it
//! is a real recording, so nothing about it is anybody's copyright. It answers just what Vizamba asks.

use std::collections::{BTreeSet, HashMap};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

// ---- the invented library ----

pub struct Song {
    pub id: String,
    pub title: String,
    pub track: u32,
    pub seconds: u32,
    pub disc: u32,
    /// Another artist than the album's (`DEMO_ODD`).
    pub artist: Option<usize>,
}

pub struct Album {
    pub id: String,
    pub name: String,
    pub artist: usize,
    pub year: u32,
    pub genre: &'static str,
    pub songs: Vec<Song>,
    /// False: the server knows no cover for it (`DEMO_ODD`).
    pub cover: bool,
}

pub struct Artist {
    pub id: String,
    pub name: &'static str,
    pub genre: &'static str,
    pub bio: &'static str,
}

pub struct Library {
    pub artists: Vec<Artist>,
    pub albums: Vec<Album>,
}

const ARTISTS: [(&str, &str, &str); 12] = [
    ("Hollow Tides", "Ambient", "Hollow Tides make slow, wide music for rainy windows: long pads, a patient piano and field recordings of a harbour that no longer exists. Their records are made to be left running."),
    ("Nova Lindqvist", "Synthwave", "Nova Lindqvist writes neon-lit night-drive music on a single analogue synthesiser and a drum machine she has had since school. Every song is built around one bass line you can hum."),
    ("The Paper Lanterns", "Indie Rock", "Four friends, two guitars and a habit of recording everything in one take. The Paper Lanterns are loud where it counts and gentle everywhere else."),
    ("Marlow & Finch", "Folk", "A duo from a small coastal town, Marlow & Finch sing close harmonies over banjo, fiddle and a borrowed church organ. Their songs are short stories with good endings."),
    ("Static Orchard", "Electronic", "Static Orchard grows glitchy, warm electronic music from broken tape machines and a garden of contact microphones. Expect rhythms that stumble on purpose."),
    ("Ines Calder", "Jazz", "Pianist and bandleader Ines Calder plays quiet, spacious jazz trios with a bass player who never rushes. Late-night music for people who listen."),
    ("Velvet Hour", "Soul", "Velvet Hour is a seven-piece band with a horn section that sounds bigger than the room. Slow-burning soul with a brass backbone."),
    ("Kite Season", "Indie Pop", "Bright, hook-filled pop from a bedroom studio. Kite Season stacks hand-claps and falsetto choruses until the song takes off."),
    ("Dune Radio", "Downtempo", "Dune Radio sends out sun-bleached downtempo, drum loops and guitars played through a lot of reverb. Best heard on a long road with the window down."),
    ("Aurelia Voss", "Classical", "Composer and cellist Aurelia Voss writes chamber music that moves like weather: sudden, then calm. She records in empty stone buildings for the room sound."),
    ("North of June", "Alternative", "North of June plays restless alternative rock with a swinging, off-kilter rhythm section, written on tour in the back of a van."),
    ("Copper Moth", "Hip-Hop", "A producer and an MC who trade verses over dusty drum breaks and bent samples of their own making. Copper Moth keep it short and sharp."),
];

const ALBUM_TITLES: [&str; 36] = [
    "Glass Weather", "Slow Harbour", "Paper Satellites", "Night Shift", "Small Fires", "The Long Way Round",
    "Soft Machines", "Yellow Season", "After the Rain Stops", "Low Light", "Open Water", "Quiet Engines",
    "Rooms We Left", "Salt and Static", "Borrowed Time", "Winter Garden", "Gold Hour", "Half Awake",
    "Maps of Nowhere", "Second Sunrise", "Tin Roof", "Distant Signals", "Velvet Curtain", "Blue Hours",
    "Little Thunder", "Daylight Savings", "Understory", "The Quiet Parade", "Echo Park Nights", "Hush Money",
    "Neon Orchard", "Winter Light", "Old Radio", "Pocket Universe", "Sleepwalkers", "Fieldwork",
];

const SONG_TITLES: [&str; 96] = [
    "Harbour Lights", "Slow Burn", "Paper Moon", "Last Bus Home", "Glass House", "Afterglow", "Winter Coat",
    "Sleepless", "Honey and Smoke", "Parallel Streets", "Cold Coffee", "Open Door", "Midnight Bloom", "Static",
    "Golden Rule", "Wild Clover", "The Quiet Part", "Daydream Season", "Orange Sky", "Safe Distance",
    "Borrowed Coat", "Satellite", "Small Talk", "Moving Shadows", "Rooftop", "Lantern", "Saltwater", "Long Exposure",
    "Better Weather", "Echo", "Switchback", "Paper Boats", "Ghost Notes", "New Maps", "Summer Static", "Tidal",
    "Hold the Rail", "Silver Linings", "Night Bus", "Marigold", "In Passing", "Stray Light", "Low Tide", "Foxglove",
    "Carousel", "Blue Hour", "Cardboard Crown", "Weekend Weather", "Underground", "Feathers", "Sundial", "Tangerine",
    "Fault Lines", "Slow Motion", "Wildflower", "Postcard", "Late Reply", "Kerosene", "Open Fields", "Starlings",
    "Quiet Hours", "Dust", "Waiting Room", "Silhouette", "Window Seat", "Cherry Wood", "Overpass", "Hours",
    "Careful Now", "Soft Landing", "Amber", "Salt Flats", "Ferris Wheel", "Heavy Water", "Dandelion", "Lowlands",
    "Half Light", "Spare Change", "The Long Goodbye", "Tin Whistle", "Evergreen", "Nightjar", "Reverie", "Thaw",
    "Distance", "Clockwork", "Harvest Lantern", "Undertow", "Paper Crown", "Lighthouse", "Morning Glory Road", "Bright Side",
    "Skyline", "Paper Candle", "Neon", "First Frost",
];

const GENRES: [&str; 12] = ["Ambient", "Synthwave", "Indie Rock", "Folk", "Electronic", "Jazz", "Soul", "Indie Pop", "Downtempo", "Classical", "Alternative", "Hip-Hop"];

pub fn mix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

fn pick(seed: u64, n: usize) -> usize {
    (mix(seed) % n as u64) as usize
}

pub fn build_library() -> Library {
    let artists: Vec<Artist> = ARTISTS.iter().enumerate().map(|(i, (name, genre, bio))| Artist { id: format!("ar{}", i + 1), name, genre, bio }).collect();
    let mut albums = Vec::new();
    let mut song_no = 0usize;
    for (a, artist) in artists.iter().enumerate() {
        for k in 0..3 {
            let n = a * 3 + k;
            let count = 8 + pick(n as u64 * 7 + 1, 3);
            let mut songs = Vec::new();
            for t in 0..count {
                song_no += 1;
                let title = SONG_TITLES[(n * 7 + t * 5 + a) % SONG_TITLES.len()];
                songs.push(Song { id: format!("s{song_no}"), title: title.to_string(), track: t as u32 + 1, seconds: 140 + pick(song_no as u64 * 13, 150) as u32, disc: 1, artist: None });
            }
            albums.push(Album { id: format!("al{}", n + 1), name: ALBUM_TITLES[n % ALBUM_TITLES.len()].to_string(), artist: a, year: 2016 + ((n * 5 + k * 3) % 10) as u32, genre: artist.genre, songs, cover: true });
        }
    }
    Library { artists, albums }
}

impl Library {
    pub fn song(&self, id: &str) -> Option<(&Song, &Album)> {
        self.albums.iter().find_map(|a| a.songs.iter().find(|s| s.id == id).map(|s| (s, a)))
    }

    fn song_json(&self, s: &Song, a: &Album) -> Value {
        let artist = &self.artists[s.artist.unwrap_or(a.artist)];
        let mut v = json!({
            "id": s.id, "title": s.title, "album": a.name, "albumId": a.id, "artist": artist.name, "artistId": artist.id,
            "track": s.track, "discNumber": s.disc, "year": a.year, "genre": a.genre, "duration": s.seconds, "coverArt": a.id,
            "suffix": "wav", "bitRate": 352, "size": wav_len(s.seconds), "contentType": "audio/wav", "isDir": false,
            "artists": [{"id": artist.id, "name": artist.name}],
        });
        without_cover(&mut v, a);
        v
    }

    fn album_json(&self, a: &Album) -> Value {
        let artist = &self.artists[a.artist];
        let mut v = json!({
            "id": a.id, "name": a.name, "artist": artist.name, "artistId": artist.id, "year": a.year,
            "songCount": a.songs.len(), "duration": a.songs.iter().map(|s| s.seconds).sum::<u32>(), "coverArt": a.id, "genre": a.genre,
            "artists": [{"id": artist.id, "name": artist.name}],
        });
        without_cover(&mut v, a);
        v
    }

    pub fn all_songs(&self) -> Vec<(&Song, &Album)> {
        self.albums.iter().flat_map(|a| a.songs.iter().map(move |s| (s, a))).collect()
    }
}

/// An album the server has no cover for says nothing about one.
fn without_cover(v: &mut Value, a: &Album) {
    if !a.cover {
        if let Some(o) = v.as_object_mut() {
            o.remove("coverArt");
        }
    }
}

// ---- what layouts trip over (`DEMO_ODD`) ----

/// The artist with a very long name without a space, and the one without a picture.
const ODD_ARTIST: usize = 11;
const FACELESS: &str = "ar11";

/// A very long artist name and album name, an album of two discs, one without a cover and one of three artists. They are
/// among the last artists, so the scenes made with the plain library stay as they are.
fn make_odd(lib: &mut Library) {
    lib.artists[ODD_ARTIST].name = "Donaudampfschifffahrtselektrizitätenhauptbetriebswerkbauunterbeamtenkapelle";
    lib.albums[27].songs.iter_mut().enumerate().for_each(|(i, s)| (s.disc, s.track) = (1 + i as u32 / 5, 1 + i as u32 % 5));
    lib.albums[30].songs.iter_mut().enumerate().for_each(|(i, s)| s.artist = [None, Some(0), Some(1), Some(2)][i % 4]);
    lib.albums[33].name = "Everything We Meant to Say Before the Last Train Left and the Lights Along the Harbour Went Out".into();
    lib.albums[34].cover = false;
}

fn odd_playlists(lib: &Library) -> Vec<(String, String, Vec<String>)> {
    let songs = |step: usize| lib.all_songs().iter().step_by(step).take(30).map(|(s, _)| s.id.clone()).collect::<Vec<_>>();
    vec![("odd1".into(), "Nothing here yet".into(), Vec::new()), (MIX_ID.into(), "Today's playlist".into(), songs(9))]
}

const MIX_ID: &str = "mix1";

/// The mix is known by its comment, as on a real server.
fn comment_of(playlist: &str) -> &'static str {
    if playlist == MIX_ID { vizamba_core::mixes::MARK_TODAY } else { "" }
}

// ---- the made-up music ----

const RATE: u32 = 22_050;

pub fn wav_len(seconds: u32) -> u64 {
    44 + seconds as u64 * RATE as u64 * 2
}

/// A few chords, a bass note and a plucked arpeggio, for `seconds`, as a 16-bit mono WAV.
pub fn make_wav(seed: u64, seconds: u32) -> Vec<u8> {
    let root = 45.0 + (mix(seed) % 12) as f32; // MIDI note of the key
    let bpm = 70.0 + (mix(seed + 1) % 55) as f32;
    let minor = !mix(seed + 2).is_multiple_of(3);
    let third = if minor { 3.0 } else { 4.0 };
    let progression = [[0.0, third, 7.0], [-4.0, third - 4.0 + 12.0, 3.0], [-2.0, 2.0, 5.0], [-5.0, -1.0, 2.0]];
    let hz = |note: f32| 440.0 * 2f32.powf((note - 69.0) / 12.0);
    let beat = 60.0 / bpm;
    let n = seconds as usize * RATE as usize;
    let mut pcm = Vec::with_capacity(44 + n * 2);
    let data = (n * 2) as u32;
    pcm.extend_from_slice(b"RIFF");
    pcm.extend_from_slice(&(36 + data).to_le_bytes());
    pcm.extend_from_slice(b"WAVEfmt ");
    for v in [16u32, 0x0001_0001, RATE, RATE * 2, 0x0010_0002] {
        pcm.extend_from_slice(&v.to_le_bytes());
    }
    pcm.extend_from_slice(b"data");
    pcm.extend_from_slice(&data.to_le_bytes());
    let tau = std::f32::consts::TAU;
    for i in 0..n {
        let t = i as f32 / RATE as f32;
        let bar = (t / (beat * 4.0)) as usize;
        let chord = progression[bar % 4];
        let in_bar = t - bar as f32 * beat * 4.0;
        // The pad: the chord's three notes, swelling in each bar.
        let swell = (in_bar / (beat * 4.0) * std::f32::consts::PI).sin().max(0.0);
        let mut v = 0.0;
        for note in chord {
            v += (tau * hz(root + 12.0 + note) * t).sin() * 0.09 * (0.35 + 0.65 * swell);
        }
        // The bass: the chord's root, on every beat, with a quick decay.
        let in_beat = in_bar % beat;
        v += (tau * hz(root - 12.0 + chord[0]) * t).sin() * 0.22 * (-in_beat * 5.0).exp();
        // The arpeggio: eighth notes through the chord, plucked.
        let step = (in_bar / (beat / 2.0)) as usize;
        let in_step = in_bar - step as f32 * beat / 2.0;
        let note = chord[step % 3] + if step % 6 >= 3 { 12.0 } else { 0.0 };
        v += (tau * hz(root + 24.0 + note) * t).sin() * 0.16 * (-in_step * 9.0).exp();
        // A slow fade in and out, so a song never starts or stops with a click.
        let edge = (t / 1.2).min(1.0).min(((seconds as f32 - t) / 2.5).clamp(0.0, 1.0));
        let sample = ((v * edge).clamp(-1.0, 1.0) * 28_000.0) as i16;
        pcm.extend_from_slice(&sample.to_le_bytes());
    }
    pcm
}

// ---- the made-up pictures ----

fn hsl(h: f32, s: f32, l: f32) -> [f32; 3] {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    [r + m, g + m, b + m]
}

fn lerp(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn smooth(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A square cover picture, drawn from a seed: one of several compositions in a palette of its own.
pub fn make_cover(number: u64, size: u32) -> Vec<u8> {
    let size = size.clamp(32, 640);
    let seed = mix(number);
    // Neighbouring numbers get colours and compositions far apart, so a shelf of covers looks varied.
    let hue = ((number * 67) % 360) as f32;
    let style = (number as usize * 5 / 2 + number as usize / 6) % 6;
    let dark = hsl(hue + 220.0, 0.55, 0.10);
    let mid = hsl(hue + 330.0, 0.65, 0.36);
    let light = hsl(hue, 0.80, 0.62);
    let pale = hsl(hue + 40.0, 0.85, 0.82);
    let (cx, cy) = (0.35 + (mix(seed + 5) % 30) as f32 / 100.0, 0.35 + (mix(seed + 6) % 30) as f32 / 100.0);
    let freq = 6.0 + (mix(seed + 7) % 8) as f32;
    let mut img = image::RgbaImage::new(size, size);
    for (px, py, out) in img.enumerate_pixels_mut() {
        let (x, y) = (px as f32 / size as f32, py as f32 / size as f32);
        let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
        let mut c = match style {
            // A low sun over layered hills.
            0 => {
                let sky = lerp(dark, mid, y * 1.3);
                let sun = smooth(0.24, 0.22, d);
                let hill1 = smooth(0.0, 0.01, y - (0.68 + 0.05 * (x * 5.0 + seed as f32).sin()));
                let hill2 = smooth(0.0, 0.01, y - (0.82 + 0.04 * (x * 7.0 + 1.0).sin()));
                let c = lerp(sky, pale, sun);
                let c = lerp(c, lerp(mid, dark, 0.4), hill1);
                lerp(c, dark, hill2)
            }
            // Rings.
            1 => {
                let ring = ((d * freq * 2.0).sin() * 0.5 + 0.5).powf(1.6);
                lerp(lerp(dark, mid, y), light, ring * smooth(0.65, 0.2, d))
            }
            // Diagonal bands.
            2 => {
                let band = (((x + y) * freq).sin() * 0.5 + 0.5).powf(2.0);
                let c = lerp(dark, mid, band);
                lerp(c, light, smooth(0.26, 0.25, d))
            }
            // A big disc on a gradient, with a thin moon.
            3 => {
                let bg = lerp(dark, mid, (x + y) / 2.0);
                let disc = smooth(0.3, 0.29, d);
                let moon = smooth(0.06, 0.055, ((x - cx - 0.32).powi(2) + (y - cy + 0.18).powi(2)).sqrt());
                lerp(lerp(bg, light, disc), pale, moon)
            }
            // A grid of squares.
            4 => {
                let (gx, gy) = ((x * 6.0).fract(), (y * 6.0).fract());
                let cell = (mix(seed + (x * 6.0) as u64 * 31 + (y * 6.0) as u64 * 7) % 100) as f32 / 100.0;
                let sq = smooth(0.46, 0.44, (gx - 0.5).abs().max((gy - 0.5).abs()));
                lerp(dark, lerp(mid, light, cell), sq)
            }
            // Mountains.
            _ => {
                let sky = lerp(mid, pale, 1.0 - y);
                let m1 = y - (0.55 + 0.25 * (x * 3.0 + (seed % 7) as f32).sin().abs());
                let m2 = y - (0.72 + 0.18 * (x * 4.5 + 2.0).sin().abs());
                let c = lerp(sky, lerp(light, dark, 0.45), smooth(0.0, 0.01, m1));
                lerp(c, dark, smooth(0.0, 0.01, m2))
            }
        };
        // A little grain, so the picture is not flat.
        let n = ((mix(seed ^ ((px as u64) << 20) ^ py as u64) % 1000) as f32 / 1000.0 - 0.5) * 0.04;
        for ch in &mut c {
            *ch = (*ch + n).clamp(0.0, 1.0);
        }
        *out = image::Rgba([(c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8, 255]);
    }
    let mut png = std::io::Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png).expect("a PNG can be written to memory");
    png.into_inner()
}

// ---- made-up lyrics ----

const LINE_A: [&str; 16] = ["The streetlights fold into the rain", "I kept your coat on the back of the chair", "Every window is a small blue screen", "We were louder than the radio", "The river takes the colour of the sky", "Somebody left a candle in the hall", "Count the stairs on the way back down", "The morning came in sideways again", "I heard the kettle sing in another room", "Paper boats on a slow canal", "The city hums like a sleeping hive", "You drew a map on the back of my hand", "Nobody told the clocks to slow", "There is dust in the light of the afternoon", "Our shadows are taller than the trees", "A train goes by and the glasses shake"];
const LINE_B: [&str; 16] = ["and I am learning how to stay", "so we can start it all again", "I will meet you where the road bends", "the way that only summer can", "carry me home before it's light", "no one is counting but the sea", "hold on to what is left of tonight", "we are the echo of a better song", "let the quiet say the rest", "everything we lost comes back as gold", "and the world turns gently on", "stay a little longer in the sun", "it was always meant to be this way", "leave the lamp on, I am nearly there", "we are all just passing through", "and the night is kind to those who wait"];

pub fn lyrics(seed: u64, seconds: u32) -> Vec<Value> {
    let mut lines = Vec::new();
    let mut t = 12_000u32;
    let mut k = 0u64;
    while t + 6_000 < seconds * 1000 {
        let line = if k.is_multiple_of(2) { LINE_A[pick(seed + k, 16)].to_string() } else { LINE_B[pick(seed + k + 99, 16)].to_string() };
        lines.push(json!({"start": t, "value": line}));
        t += 4_200 + (mix(seed + k) % 2_400) as u32;
        k += 1;
        if k.is_multiple_of(8) {
            t += 9_000; // an instrumental between the verses
        }
    }
    lines
}

// ---- the server ----

type CoverCache = Mutex<HashMap<(String, u32), Arc<Vec<u8>>>>;

struct State {
    library: Library,
    starred: Mutex<BTreeSet<String>>,
    playlists: Mutex<Vec<(String, String, Vec<String>)>>,
    plays: Mutex<HashMap<String, u32>>,
    covers: CoverCache,
    /// The share links made so far: (id, url).
    shares: Mutex<Vec<(String, String)>>,
    /// The port this server listens on (the stations' addresses name it).
    port: u16,
    /// The rules of the smart playlists (`DEMO_SMART`): playlist id -> Navidrome's rules JSON. They are also in `playlists`.
    smart: Mutex<Vec<(String, Value)>>,
}

/// Switches for trying the discovery features (environment variables, any value switches one on):
/// `DEMO_LISTENBRAINZ` adds the playlists a ListenBrainz plugin makes, `DEMO_NO_SONIC` leaves `sonicSimilarity` out of
/// the extensions, `DEMO_NO_SHARES` answers the share calls with 501 as Navidrome does when sharing is off, `DEMO_SMART` makes
/// the server a Navidrome with its own login and `/api/playlist` (three smart playlists, one with rules the editor cannot
/// show; log in as `demo` to own them), `DEMO_ODD` adds what layouts trip over (`make_odd`, `odd_playlists`).
fn on(name: &str) -> bool {
    std::env::var_os(name).is_some()
}

pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    out.push(v);
                    i += 2;
                } else {
                    out.push(b'%');
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn envelope(body: Value) -> Value {
    let kind = if on("DEMO_SMART") { "navidrome" } else { "vizamba-demo" };
    let mut base = json!({"status": "ok", "version": "1.16.1", "type": kind, "serverVersion": "1.0", "openSubsonic": true});
    if let (Some(b), Some(extra)) = (base.as_object_mut(), body.as_object()) {
        for (k, v) in extra {
            b.insert(k.clone(), v.clone());
        }
    }
    json!({ "subsonic-response": base })
}

fn error(code: i64, message: &str) -> Value {
    json!({"subsonic-response": {"status": "failed", "version": "1.16.1", "error": {"code": code, "message": message}}})
}

pub fn respond(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let head = format!("HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\nAccess-Control-Allow-Origin: *\r\n\r\n", body.len());
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
}

fn handle(mut stream: TcpStream, state: Arc<State>) {
    let mut line = String::new();
    let mut length = 0usize;
    let body: Vec<u8> = {
        let mut reader = BufReader::new(&stream);
        if reader.read_line(&mut line).is_err() {
            return;
        }
        // The headers are read to the end; only the length of a body matters (the native API's JSON).
        let mut header = String::new();
        while reader.read_line(&mut header).is_ok_and(|n| n > 2) {
            if let Some(v) = header.to_lowercase().strip_prefix("content-length:") {
                length = v.trim().parse().unwrap_or(0);
            }
            header.clear();
        }
        let mut wanted = vec![0; length.min(1 << 20)];
        let _ = std::io::Read::read_exact(&mut reader, &mut wanted);
        wanted
    };
    let target = line.split_whitespace().nth(1).unwrap_or("/");
    let verb = line.split_whitespace().next().unwrap_or("GET").to_string();
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if on("DEMO_SMART") && (path.starts_with("/api/") || path.starts_with("/auth/")) {
        return native(&mut stream, &state, &verb, path, &body);
    }
    let q: HashMap<String, String> = query.split('&').filter(|p| !p.is_empty()).map(|p| p.split_once('=').unwrap_or((p, ""))).map(|(k, v)| (percent_decode(k), percent_decode(v))).collect();
    let all: Vec<(String, String)> = query.split('&').filter(|p| !p.is_empty()).map(|p| p.split_once('=').unwrap_or((p, ""))).map(|(k, v)| (percent_decode(k), percent_decode(v))).collect();
    let method = path.rsplit('/').next().unwrap_or("").trim_end_matches(".view").to_string();
    let lib = &state.library;
    let get = |k: &str| q.get(k).map(String::as_str).unwrap_or("");
    let number = |k: &str, default: usize| q.get(k).and_then(|v| v.parse::<usize>().ok()).unwrap_or(default);

    if let Some(station) = path.strip_prefix("/radio/") {
        return radio_stream(stream, station);
    }
    match method.as_str() {
        "stream" | "download" => {
            let Some((s, _)) = lib.song(get("id")) else { return respond(&mut stream, "404 Not Found", "text/plain", b"no such song") };
            let seed = mix(s.id.bytes().fold(7u64, |a, b| a * 31 + b as u64));
            let wav = make_wav(seed, s.seconds);
            respond(&mut stream, "200 OK", "audio/wav", &wav);
        }
        "getCoverArt" if on("DEMO_ODD") && get("id") == FACELESS => respond(&mut stream, "404 Not Found", "text/plain", b"no picture"),
        "getCoverArt" | "getAvatar" => {
            let id = if method == "getAvatar" { "avatar" } else { get("id") }.to_string();
            let size = number("size", 300) as u32;
            let key = (id.clone(), size);
            let cached = state.covers.lock().ok().and_then(|c| c.get(&key).cloned());
            let png = match cached {
                Some(p) => p,
                None => {
                    // An artist's picture is drawn from its own seed; a song uses its album's cover.
                    let id_for_seed = lib.song(&id).map_or(id.clone(), |(_, a)| a.id.clone());
                    let digits: u64 = id_for_seed.chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0);
                    let number = if id_for_seed.starts_with("ar") { 40 + digits } else { digits };
                    let p = Arc::new(make_cover(number, size));
                    if let Ok(mut c) = state.covers.lock() {
                        c.insert(key, p.clone());
                    }
                    p
                }
            };
            respond(&mut stream, "200 OK", "image/png", &png);
        }
        "createShare" | "getShares" | "deleteShare" if on("DEMO_NO_SHARES") => respond(&mut stream, "501 Not Implemented", "text/plain", b"sharing is disabled"),
        _ => {
            let body = answer(&state, &method, &q, &all, number("size", 20), number("offset", 0));
            respond(&mut stream, "200 OK", "application/json", body.to_string().as_bytes());
        }
    }
}

/// A station on the air: ten minutes of the made-up music sent at the speed it plays, with a title line woven in every
/// `ICY_EVERY` bytes for stations 1 and 3 (station 2 sends none); `/radio/3.pls` is a playlist file that points at station 1.
fn radio_stream(mut stream: TcpStream, station: &str) {
    const ICY_EVERY: usize = 16_000;
    if station.ends_with(".pls") {
        let port = stream.local_addr().map_or(4533, |a| a.port());
        let body = format!("[playlist]\nNumberOfEntries=1\nFile1=http://127.0.0.1:{port}/radio/1\nTitle1=Demo FM\nLength1=-1\nVersion=2\n");
        return respond(&mut stream, "200 OK", "audio/x-scpls", body.as_bytes());
    }
    let with_titles = station != "2";
    let wav = make_wav(mix(99 + station.len() as u64 + station.bytes().map(u64::from).sum::<u64>()), 600);
    let head = format!("HTTP/1.0 200 OK\r\nContent-Type: audio/wav\r\nicy-name: Demo\r\n{}Connection: close\r\n\r\n", if with_titles { format!("icy-metaint: {ICY_EVERY}\r\n") } else { String::new() });
    if stream.write_all(head.as_bytes()).is_err() {
        return;
    }
    let titles = ["Hollow Tides - Harbour Lights", "Nova Lindqvist - Night Drive", "Ines Calder - Quiet Room", ""];
    let mut block = 0usize;
    let pace = std::time::Duration::from_millis(250);
    for chunk in wav.chunks(ICY_EVERY) {
        if stream.write_all(chunk).is_err() {
            return;
        }
        if with_titles && chunk.len() == ICY_EVERY {
            let mut meta = format!("StreamTitle='{}';", titles[block / 4 % titles.len()]).into_bytes();
            // The title changes every few blocks, so a listener sees it change.
            if !block.is_multiple_of(4) {
                meta.clear();
            }
            meta.resize(meta.len().div_ceil(16) * 16, 0);
            if stream.write_all(&[(meta.len() / 16) as u8]).is_err() || stream.write_all(&meta).is_err() {
                return;
            }
            block += 1;
        }
        // 22,050 samples of 2 bytes a second: a chunk of ICY_EVERY bytes plays for about 0.36 s.
        std::thread::sleep(pace.mul_f32(ICY_EVERY as f32 / (RATE as f32 * 2.0) / 0.25 * 0.9));
    }
}

/// The songs a smart playlist holds in the demo: its rules are not evaluated, a slice of the library as long as its limit.
fn smart_songs(state: &State, rules: &Value) -> Vec<String> {
    let ids: Vec<String> = state.library.all_songs().iter().map(|(s, _)| s.id.clone()).collect();
    let n = rules.get("limit").and_then(Value::as_u64).unwrap_or(15) as usize;
    (0..n.min(ids.len())).map(|i| ids[(i * 5 + rules.to_string().len()) % ids.len()].clone()).collect()
}

/// Navidrome's own API as far as smart playlists go (`DEMO_SMART`): `POST /auth/login`, then `/api/playlist` with the token.
fn native(stream: &mut TcpStream, state: &State, verb: &str, path: &str, body: &[u8]) {
    let json_body: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let send = |stream: &mut TcpStream, status: &str, v: Value| respond(stream, status, "application/json", v.to_string().as_bytes());
    if path == "/auth/login" {
        return send(stream, "200 OK", json!({"id": "u1", "name": "Demo", "username": "demo", "isAdmin": false, "token": "demo-token"}));
    }
    let row = |id: &str, name: &str, songs: &[String], rules: Option<&Value>| {
        json!({"id": id, "name": name, "comment": "", "public": false, "ownerId": "u1", "ownerName": "demo", "songCount": songs.len(), "rules": rules})
    };
    let rules_of = |id: &str| state.smart.lock().ok().and_then(|s| s.iter().find(|(i, _)| i == id).map(|(_, r)| r.clone()));
    let id = path.strip_prefix("/api/playlist/").unwrap_or("");
    if verb != "GET" {
        eprintln!("{verb} {path} {json_body}");
    }
    match (verb, path) {
        ("GET", "/api/playlist") => {
            let lists = state.playlists.lock().map(|p| p.clone()).unwrap_or_default();
            send(stream, "200 OK", Value::Array(lists.iter().map(|(i, n, s)| row(i, n, s, rules_of(i).as_ref())).collect()));
        }
        ("GET", _) if !id.is_empty() => {
            let lists = state.playlists.lock().map(|p| p.clone()).unwrap_or_default();
            match lists.iter().find(|(i, _, _)| i == id) {
                Some((i, n, s)) => send(stream, "200 OK", row(i, n, s, rules_of(i).as_ref())),
                None => send(stream, "404 Not Found", json!({"error": "not found"})),
            }
        }
        ("POST", "/api/playlist") => {
            let (Some(name), Some(rules)) = (json_body.get("name").and_then(Value::as_str), json_body.get("rules").filter(|r| r.is_object())) else {
                return send(stream, "422 Unprocessable Entity", json!({"error": "invalid"}));
            };
            let songs = smart_songs(state, rules);
            let id = format!("sp{}", state.playlists.lock().map(|p| p.len()).unwrap_or(0) + 1);
            if let (Ok(mut p), Ok(mut s)) = (state.playlists.lock(), state.smart.lock()) {
                p.push((id.clone(), name.to_string(), songs));
                s.push((id.clone(), rules.clone()));
            }
            send(stream, "200 OK", json!({"id": id}));
        }
        ("PUT", _) if !id.is_empty() => {
            let found = state.playlists.lock().map(|p| p.iter().any(|(i, _, _)| i == id)).unwrap_or(false);
            if !found {
                return send(stream, "404 Not Found", json!({"error": "not found"}));
            }
            let songs = json_body.get("rules").filter(|r| r.is_object()).map(|r| smart_songs(state, r));
            if let (Ok(mut p), Ok(mut s)) = (state.playlists.lock(), state.smart.lock()) {
                if let Some(entry) = p.iter_mut().find(|(i, _, _)| i == id) {
                    if let Some(name) = json_body.get("name").and_then(Value::as_str) {
                        entry.1 = name.to_string();
                    }
                    if let (Some(songs), Some(rules)) = (songs, json_body.get("rules")) {
                        entry.2 = songs;
                        s.retain(|(i, _)| i != id);
                        s.push((id.to_string(), rules.clone()));
                    }
                }
            }
            send(stream, "200 OK", json!({"id": id}));
        }
        _ => send(stream, "404 Not Found", json!({"error": "not found"})),
    }
}

fn answer(state: &State, method: &str, q: &HashMap<String, String>, all: &[(String, String)], size: usize, offset: usize) -> Value {
    let lib = &state.library;
    let get = |k: &str| q.get(k).map(String::as_str).unwrap_or("");
    let starred = || state.starred.lock().map(|s| s.clone()).unwrap_or_default();
    let song_obj = |id: &str| lib.song(id).map(|(s, a)| lib.song_json(s, a));
    match method {
        "ping" | "scrobble" | "setRating" => envelope(json!({})),
        "star" | "unstar" => {
            if let Ok(mut s) = state.starred.lock() {
                for (k, v) in all.iter().filter(|(k, _)| k == "id") {
                    let _ = k;
                    if method == "star" {
                        s.insert(v.clone());
                    } else {
                        s.remove(v);
                    }
                }
            }
            envelope(json!({}))
        }
        "getArtists" => {
            let mut by_letter: std::collections::BTreeMap<String, Vec<Value>> = std::collections::BTreeMap::new();
            for a in &lib.artists {
                let count = lib.albums.iter().filter(|al| lib.artists[al.artist].id == a.id).count();
                by_letter.entry(a.name.chars().next().unwrap_or('#').to_uppercase().to_string()).or_default().push(json!({"id": a.id, "name": a.name, "albumCount": count, "coverArt": a.id}));
            }
            let index: Vec<Value> = by_letter.into_iter().map(|(n, artist)| json!({"name": n, "artist": artist})).collect();
            envelope(json!({"artists": {"ignoredArticles": "", "index": index}}))
        }
        "getArtist" => match lib.artists.iter().find(|a| a.id == get("id")) {
            Some(a) => {
                let albums: Vec<Value> = lib.albums.iter().filter(|al| lib.artists[al.artist].id == a.id).map(|al| lib.album_json(al)).collect();
                envelope(json!({"artist": {"id": a.id, "name": a.name, "albumCount": albums.len(), "coverArt": a.id, "album": albums}}))
            }
            None => error(70, "artist not found"),
        },
        "getAlbum" => match lib.albums.iter().find(|a| a.id == get("id")) {
            Some(al) => {
                let mut v = lib.album_json(al);
                v["song"] = Value::Array(al.songs.iter().map(|s| lib.song_json(s, al)).collect());
                envelope(json!({"album": v}))
            }
            None => error(70, "album not found"),
        },
        "getAlbumList2" => {
            let mut albums: Vec<&Album> = lib.albums.iter().collect();
            match get("type") {
                "alphabeticalByName" => albums.sort_by(|a, b| a.name.cmp(&b.name)),
                "newest" => albums.sort_by(|a, b| b.year.cmp(&a.year).then(b.id.cmp(&a.id))),
                "frequent" | "highest" => albums.sort_by_key(|a| (mix(a.id.bytes().fold(3u64, |x, b| x * 17 + b as u64)) % 1000) as i64),
                _ => {}
            }
            let page: Vec<Value> = albums.into_iter().skip(offset).take(size).map(|a| lib.album_json(a)).collect();
            envelope(json!({"albumList2": {"album": page}}))
        }
        "search3" => {
            let query = get("query").to_lowercase();
            let count = q.get("songCount").and_then(|v| v.parse().ok()).unwrap_or(0usize);
            let from = q.get("songOffset").and_then(|v| v.parse().ok()).unwrap_or(0usize);
            let songs: Vec<Value> = lib
                .all_songs()
                .into_iter()
                .filter(|(s, a)| query.is_empty() || s.title.to_lowercase().contains(&query) || a.name.to_lowercase().contains(&query) || lib.artists[a.artist].name.to_lowercase().contains(&query))
                .skip(from)
                .take(count)
                .map(|(s, a)| lib.song_json(s, a))
                .collect();
            envelope(json!({"searchResult3": {"song": songs}}))
        }
        "getStarred2" => envelope(json!({"starred2": {"song": starred().iter().filter_map(|id| song_obj(id)).collect::<Vec<_>>()}})),
        "getPlaylists" => {
            let lists = state.playlists.lock().map(|p| p.clone()).unwrap_or_default();
            let out: Vec<Value> = lists
                .iter()
                .map(|(id, name, songs)| json!({"id": id, "name": name, "songCount": songs.len(), "duration": songs.iter().filter_map(|s| lib.song(s)).map(|(s, _)| s.seconds).sum::<u32>(), "owner": "demo", "comment": comment_of(id)}))
                .collect();
            envelope(json!({"playlists": {"playlist": out}}))
        }
        "getPlaylist" => {
            let lists = state.playlists.lock().map(|p| p.clone()).unwrap_or_default();
            match lists.iter().find(|(id, _, _)| id == get("id")) {
                Some((id, name, songs)) => {
                    let entry: Vec<Value> = songs.iter().filter_map(|s| song_obj(s)).collect();
                    envelope(json!({"playlist": {"id": id, "name": name, "songCount": entry.len(), "duration": songs.iter().filter_map(|s| lib.song(s)).map(|(s, _)| s.seconds).sum::<u32>(), "owner": "demo", "comment": comment_of(id), "entry": entry}}))
                }
                None => error(70, "playlist not found"),
            }
        }
        "createPlaylist" => {
            if let Ok(mut p) = state.playlists.lock() {
                let id = format!("pl{}", p.len() + 1);
                p.push((id, get("name").to_string(), all.iter().filter(|(k, _)| k == "songId").map(|(_, v)| v.clone()).collect()));
            }
            envelope(json!({}))
        }
        "updatePlaylist" => {
            if let Ok(mut p) = state.playlists.lock() {
                if let Some(entry) = p.iter_mut().find(|(id, _, _)| id == get("playlistId")) {
                    entry.2.extend(all.iter().filter(|(k, _)| k == "songIdToAdd").map(|(_, v)| v.clone()));
                    if let Some(i) = q.get("songIndexToRemove").and_then(|v| v.parse::<usize>().ok()).filter(|i| *i < entry.2.len()) {
                        entry.2.remove(i);
                    }
                }
            }
            envelope(json!({}))
        }
        "deletePlaylist" => {
            if let Ok(mut p) = state.playlists.lock() {
                p.retain(|(id, _, _)| id != get("id"));
            }
            envelope(json!({}))
        }
        "getOpenSubsonicExtensions" => {
            let mut list = vec![json!({"name": "songLyrics", "versions": [1]})];
            if !on("DEMO_NO_SONIC") {
                list.push(json!({"name": "sonicSimilarity", "versions": [1]}));
            }
            envelope(json!({"openSubsonicExtensions": list}))
        }
        // Songs of the same genre as the seed, then the rest, never the seed. The first artist has "nothing similar", so the
        // empty answer can be seen too.
        "getSimilarSongs" | "getSimilarSongs2" | "getSonicSimilarTracks" => {
            let id = get("id");
            let seed_artist = lib.artists.iter().position(|a| a.id == id).or_else(|| lib.albums.iter().find(|a| a.id == id).map(|a| a.artist)).or_else(|| lib.song(id).map(|(_, a)| a.artist));
            if seed_artist == Some(0) {
                return if method == "getSonicSimilarTracks" { envelope(json!({"sonicMatch": []})) } else { envelope(json!({"similarSongs": {}})) };
            }
            let genre = seed_artist.map(|i| lib.artists[i].genre);
            let mut songs: Vec<(&Song, &Album)> = lib.all_songs().into_iter().filter(|(s, a)| s.id != id && a.id != id && Some(a.artist) != seed_artist.filter(|_| method == "getSimilarSongs2")).collect();
            songs.sort_by_key(|(s, a)| (Some(a.genre) != genre, mix(s.id.bytes().fold(11u64, |x, b| x * 31 + b as u64))));
            let count = q.get("count").and_then(|c| c.parse().ok()).unwrap_or(50usize);
            let objs: Vec<Value> = songs.into_iter().take(count).map(|(s, a)| lib.song_json(s, a)).collect();
            match method {
                "getSonicSimilarTracks" => envelope(json!({"sonicMatch": objs.into_iter().map(|e| json!({"entry": e, "similarity": 0.8})).collect::<Vec<_>>()})),
                "getSimilarSongs2" => envelope(json!({"similarSongs2": {"song": objs}})),
                _ => envelope(json!({"similarSongs": {"song": objs}})),
            }
        }
        "createShare" => {
            let mut shares = state.shares.lock().unwrap_or_else(|e| e.into_inner());
            let id = format!("sh{}", shares.len() + 1);
            let url = format!("http://127.0.0.1:4533/share/{id}x8Kd2");
            shares.push((id.clone(), url.clone()));
            envelope(json!({"shares": {"share": [{"id": id, "url": url, "username": "demo", "description": get("description")}]}}))
        }
        "getShares" => {
            let shares = state.shares.lock().map(|s| s.clone()).unwrap_or_default();
            envelope(json!({"shares": {"share": shares.iter().map(|(id, url)| json!({"id": id, "url": url, "username": "demo"})).collect::<Vec<_>>()}}))
        }
        "deleteShare" => {
            if let Ok(mut shares) = state.shares.lock() {
                shares.retain(|(id, _)| id != get("id"));
            }
            envelope(json!({}))
        }
        // Three made-up stations (none with DEMO_NO_RADIO, a server without any): one with title lines, one without, one behind
        // a playlist file. They are streamed by `radio_stream`, paced like the real thing.
        "getInternetRadioStations" => {
            let port = state.port;
            let stations = if on("DEMO_NO_RADIO") {
                Vec::new()
            } else {
                vec![
                    json!({"id": "rd1", "name": "Demo FM", "streamUrl": format!("http://127.0.0.1:{port}/radio/1"), "homePageUrl": "https://demo.example/fm"}),
                    json!({"id": "rd2", "name": "Hollow Tides Radio", "streamUrl": format!("http://127.0.0.1:{port}/radio/2")}),
                    json!({"id": "rd3", "name": "Night Shift (a playlist file)", "streamUrl": format!("http://127.0.0.1:{port}/radio/3.pls")}),
                ]
            };
            envelope(json!({"internetRadioStations": {"internetRadioStation": stations}}))
        }
        "getArtistInfo2" => {
            let bio = lib.artists.iter().find(|a| a.id == get("id")).map_or("", |a| a.bio);
            envelope(json!({"artistInfo2": {"biography": bio}}))
        }
        "getLyricsBySongId" => match lib.song(get("id")) {
            Some((s, _)) => {
                let seed = mix(s.id.bytes().fold(5u64, |a, b| a * 29 + b as u64));
                envelope(json!({"lyricsList": {"structuredLyrics": [{"lang": "en", "synced": true, "offset": 0, "line": lyrics(seed, s.seconds)}]}}))
            }
            None => envelope(json!({"lyricsList": {"structuredLyrics": []}})),
        },
        "getNowPlaying" => {
            // Two other listeners, so the Online activity widget has something to show.
            let songs = lib.all_songs();
            let entries: Vec<Value> = [("mira", 1usize, 2u32, "Vizamba"), ("jonas", 41, 7, "Phone")]
                .iter()
                .filter_map(|(user, at, minutes, player)| {
                    let (s, a) = songs.get(*at * 3 % songs.len())?;
                    let mut v = lib.song_json(s, a);
                    v["username"] = json!(user);
                    v["minutesAgo"] = json!(minutes);
                    v["playerName"] = json!(player);
                    Some(v)
                })
                .collect();
            envelope(json!({"nowPlaying": {"entry": entries}}))
        }
        _ => error(0, "not implemented in the demo server"),
    }
}

fn main() {
    let port: u16 = std::env::args().nth(1).and_then(|p| p.parse().ok()).unwrap_or(4533);
    let mut library = build_library();
    if on("DEMO_ODD") {
        make_odd(&mut library);
    }
    // A few playlists and favourites, made from the library.
    let ids: Vec<String> = library.all_songs().iter().map(|(s, _)| s.id.clone()).collect();
    let take = |from: usize, step: usize, n: usize| -> Vec<String> { (0..n).map(|i| ids[(from + i * step) % ids.len()].clone()).collect() };
    let mut playlists = vec![
        ("pl1".to_string(), "Late night drive".to_string(), take(12, 7, 14)),
        ("pl2".to_string(), "Deep focus".to_string(), take(30, 5, 18)),
        ("pl3".to_string(), "Sunday morning".to_string(), take(55, 3, 12)),
        ("pl4".to_string(), "Road trip".to_string(), take(90, 11, 20)),
        ("pl5".to_string(), "Rainy day".to_string(), take(5, 13, 10)),
    ];
    if on("DEMO_LISTENBRAINZ") {
        playlists.push(("lb1".to_string(), "ListenBrainz Daily Jams".to_string(), take(8, 9, 30)));
        playlists.push(("lb2".to_string(), "ListenBrainz Weekly Jams".to_string(), take(21, 4, 30)));
        playlists.push(("lb3".to_string(), "ListenBrainz Weekly Exploration".to_string(), take(40, 6, 25)));
    }
    if on("DEMO_ODD") {
        playlists.extend(odd_playlists(&library));
    }
    // `DEMO_SMART`: three smart playlists; the last one has a group inside a group, which the editor leaves alone.
    let mut smart: Vec<(String, Value)> = Vec::new();
    if on("DEMO_SMART") {
        for (id, name, rules) in [
            ("sp1", "Jazz from the sixties", json!({"all": [{"contains": {"genre": "jazz"}}, {"inTheRange": {"year": [1960, 1969]}}], "sort": "-rating,title", "limit": 25})),
            ("sp2", "Not played lately", json!({"any": [{"notInTheLast": {"lastplayed": 90}}, {"is": {"playcount": 0}}], "sort": "random", "limit": 40, "refreshDelay": "1d"})),
            ("sp3", "Favourites or long songs", json!({"all": [{"any": [{"is": {"loved": true}}, {"gt": {"duration": 400}}]}], "limit": 30})),
        ] {
            playlists.push((id.to_string(), name.to_string(), (0..rules["limit"].as_u64().unwrap_or(15) as usize).map(|i| ids[(i * 5 + id.len()) % ids.len()].clone()).collect()));
            smart.push((id.to_string(), rules));
        }
    }
    let starred: BTreeSet<String> = take(3, 17, 16).into_iter().collect();
    let state = Arc::new(State { library, starred: Mutex::new(starred), playlists: Mutex::new(playlists), plays: Mutex::new(HashMap::new()), covers: Mutex::new(HashMap::new()), shares: Mutex::new(Vec::new()), port, smart: Mutex::new(smart) });
    let _ = &state.plays;
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap_or_else(|e| panic!("cannot listen on port {port}: {e}"));
    let total: usize = state.library.albums.iter().map(|a| a.songs.len()).sum();
    eprintln!("Vizamba demo server: {} artists, {} albums, {} songs on http://127.0.0.1:{port} (any user name and password)", state.library.artists.len(), state.library.albums.len(), total);
    for conn in listener.incoming().flatten() {
        let state = state.clone();
        std::thread::spawn(move || handle(conn, state));
    }
    let _ = GENRES;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `DEMO_ODD` holds everything a layout is likely to trip over, and leaves the rest of the library as it is.
    #[test]
    fn odd_library_has_every_odd_thing() {
        let (plain, mut odd) = (build_library(), build_library());
        make_odd(&mut odd);
        let name = odd.artists[ODD_ARTIST].name;
        assert!(name.chars().count() >= 60 && !name.contains(' '), "{name}");
        assert!(odd.albums.iter().any(|a| a.name.chars().count() >= 90), "a long album name");
        assert!(odd.albums.iter().any(|a| a.songs.iter().any(|s| s.disc == 2) && a.songs.iter().any(|s| s.disc == 1)), "two discs");
        let singers = |a: &Album| a.songs.iter().map(|s| s.artist.unwrap_or(a.artist)).collect::<BTreeSet<_>>().len();
        assert!(odd.albums.iter().any(|a| singers(a) >= 3), "songs of three artists");
        let bare = odd.albums.iter().find(|a| !a.cover).expect("an album without a cover");
        assert!(odd.album_json(bare).get("coverArt").is_none());
        assert!(odd.song_json(&bare.songs[0], bare).get("coverArt").is_none());
        // The first nine artists, whom the pictures of the release page show, stay as they were.
        for (a, b) in plain.artists.iter().zip(&odd.artists).take(9) {
            assert_eq!(a.name, b.name);
        }
        let lists = odd_playlists(&odd);
        assert!(lists.iter().any(|(_, _, songs)| songs.is_empty()), "an empty playlist");
        assert!(lists.iter().any(|(id, _, _)| comment_of(id).starts_with(vizamba_core::mixes::MARK)), "a mix");
    }
}
