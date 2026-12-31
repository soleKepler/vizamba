//! Control Vizamba from KDE's KRunner (Alt+Space, or the search of the application launcher).
//!
//! KRunner talks to "D-Bus runners": a program that owns a name on the session bus and answers
//! `org.kde.krunner1` (`Match`, `Actions`, `Run`). Vizamba is that program while it is running; a small
//! `.desktop` file in `~/.local/share/krunner/dbusplugins/` tells KRunner where to ask. Nothing is sent
//! anywhere: the library names KRunner asks about stay on this computer, on the session bus.
//!
//! What can be typed: `play`, `pause`, `next`, `previous`, `shuffle`, `volume 40`, and the name of a song, an
//! album or an artist (optionally after `play` or `queue`). The matching is pure (`search`, `command_for`) so
//! it is tested without a bus.

use std::sync::{Arc, Mutex};

use vizamba_storage::model::{Album, Artist, Song};
use vizamba_storage::LibrarySnapshot;
use vizamba_storage::textmatch::{self, Query};

use crate::i18n;

/// What KRunner asked Vizamba to do, in the app's own terms.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Play,
    Pause,
    Next,
    Previous,
    ToggleShuffle,
    /// 0.0 to 1.0.
    Volume(f32),
    PlaySong(String),
    QueueSong(String),
    /// Play this album from its first song.
    PlayAlbum(String),
    OpenAlbum(String),
    OpenArtist(String),
    /// Open Vizamba on Home with this text in the search (`!vz text`).
    Search(String),
}

/// One line of KRunner's list.
#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    /// What `Run` gets back: `kind:id`, so no state is kept between `Match` and `Run`.
    pub id: String,
    pub text: String,
    pub subtext: String,
    pub icon: &'static str,
    /// 0.0 to 1.0.
    pub relevance: f64,
    /// KRunner's match type: 100 exact (a command), 30 possible (a library result).
    pub kind: i32,
    /// The actions offered besides the default one (`queue`, `open`).
    pub actions: Vec<&'static str>,
}

const EXACT: i32 = 100;
const POSSIBLE: i32 = 30;
const MAX_SONGS: usize = 6;
const MAX_ALBUMS: usize = 3;
const MAX_ARTISTS: usize = 3;
/// A library search needs at least this many characters (KRunner asks on every key).
const MIN_QUERY: usize = 2;

/// A transport word typed on its own (or with a number, for the volume). The words to type are the same in every language; what is
/// shown for them (the second part) is the English text, translated by [`search`].
pub fn command_for(query: &str) -> Option<(Command, &'static str, &'static str)> {
    let q = query.trim().to_lowercase();
    let mut words = q.split_whitespace();
    let first = words.next()?;
    let rest: Vec<&str> = words.collect();
    match (first, rest.as_slice()) {
        ("play" | "resume", []) => Some((Command::Play, "Play", "media-playback-start")),
        ("pause" | "stop", []) => Some((Command::Pause, "Pause", "media-playback-pause")),
        ("next" | "skip", []) => Some((Command::Next, "Next song", "media-skip-forward")),
        ("previous" | "prev" | "back", []) => Some((Command::Previous, "Previous song", "media-skip-backward")),
        ("shuffle", []) => Some((Command::ToggleShuffle, "Shuffle on or off", "media-playlist-shuffle")),
        ("volume" | "vol", [n]) => {
            let n: f32 = n.trim_end_matches('%').parse().ok()?;
            (0.0..=100.0).contains(&n).then(|| (Command::Volume(n / 100.0), "Set the volume", "audio-volume-medium"))
        }
        _ => None,
    }
}

/// The words a library search is made of: what comes after `play` or `queue`, else everything.
fn library_words(query: &str) -> &str {
    let q = query.trim();
    for prefix in ["play ", "queue ", "add "] {
        // `get`: the cut may fall inside a letter of another alphabet.
        if q.len() > prefix.len() && q.get(..prefix.len()).is_some_and(|head| head.eq_ignore_ascii_case(prefix)) {
            return q[prefix.len()..].trim();
        }
    }
    q
}

/// The trigger that asks for Vizamba on purpose: `!vz`, then what to look for (`!vz blue`, `!vz pause`).
pub const TRIGGER: &str = "!vz";
/// The trigger from when the program was called SoundEra: still understood.
const OLD_TRIGGER: &str = "!se";

/// What follows the trigger, when the query starts with it (`None` when it does not).
fn after_trigger(query: &str) -> Option<&str> {
    let q = query.trim_start();
    [TRIGGER, OLD_TRIGGER].iter().find_map(|trigger| {
        let head = q.get(..trigger.len())?;
        if !head.eq_ignore_ascii_case(trigger) {
            return None;
        }
        let rest = &q[trigger.len()..];
        (rest.is_empty() || rest.starts_with(char::is_whitespace)).then(|| rest.trim())
    })
}

/// The transport commands and the songs, albums and artists that match what was typed.
pub fn search(songs: &[Song], albums: &[Album], artists: &[Artist], query: &str) -> Vec<Match> {
    let mut out = Vec::new();
    let triggered = after_trigger(query);
    let query = triggered.unwrap_or(query);
    if let Some(rest) = triggered {
        if rest.is_empty() {
            out.push(Match { id: String::new(), text: i18n::tr("Search Vizamba: type a song, an album or an artist").to_string(), subtext: "Vizamba".to_string(), icon: "system-search", relevance: 1.0, kind: EXACT, actions: Vec::new() });
            return out;
        }
    }
    if let Some((command, words, icon)) = command_for(query) {
        let id = match &command {
            Command::Play => "play".to_string(),
            Command::Pause => "pause".to_string(),
            Command::Next => "next".to_string(),
            Command::Previous => "previous".to_string(),
            Command::ToggleShuffle => "shuffle".to_string(),
            Command::Volume(v) => format!("volume:{}", (v * 100.0).round() as u32),
            _ => String::new(),
        };
        let subtext = if let Command::Volume(v) = &command { format!("{}%", (v * 100.0).round() as u32) } else { "Vizamba".to_string() };
        out.push(Match { id, text: i18n::tr(words).to_string(), subtext, icon, relevance: 1.0, kind: EXACT, actions: Vec::new() });
        return out;
    }
    let typed = library_words(query);
    if let Some(rest) = triggered {
        // `!vz text` always offers to open Vizamba with the text in its search, first.
        out.push(Match { id: format!("search:{rest}"), text: i18n::trf("Search Vizamba for “{}”", &[rest.to_string()]), subtext: "Vizamba".to_string(), icon: "system-search", relevance: 1.0, kind: EXACT, actions: Vec::new() });
    }
    if typed.chars().count() < MIN_QUERY {
        return out;
    }
    let q = Query::new(typed);
    let mut best: Vec<(u32, &Song)> = songs
        .iter()
        .filter_map(|s| {
            let text = textmatch::fold(&format!("{} {}", s.title, s.artist.as_deref().unwrap_or("")));
            textmatch::score(&text, &q).map(|sc| (sc.0, s))
        })
        .collect();
    best.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.title.cmp(&b.1.title)));
    for (score, s) in best.into_iter().take(MAX_SONGS) {
        out.push(Match {
            id: format!("song:{}", s.id),
            text: s.title.clone(),
            subtext: [s.artist.as_deref(), s.album.as_deref()].into_iter().flatten().collect::<Vec<_>>().join(" · "),
            icon: "audio-x-generic",
            relevance: relevance(score),
            kind: POSSIBLE,
            actions: vec!["queue"],
        });
    }
    let mut best: Vec<(u32, &Album)> = albums
        .iter()
        .filter_map(|a| {
            let text = textmatch::fold(&format!("{} {}", a.name, a.artist.as_deref().unwrap_or("")));
            textmatch::score(&text, &q).map(|sc| (sc.0, a))
        })
        .collect();
    best.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    for (score, a) in best.into_iter().take(MAX_ALBUMS) {
        out.push(Match {
            id: format!("album:{}", a.id),
            text: a.name.clone(),
            subtext: format!("{} · {}", i18n::tr("Album"), a.artist.as_deref().unwrap_or("")),
            icon: "media-optical-audio",
            relevance: relevance(score) * 0.95,
            kind: POSSIBLE,
            actions: vec!["open"],
        });
    }
    let mut best: Vec<(u32, &Artist)> = artists
        .iter()
        .filter_map(|a| textmatch::score(&textmatch::fold(&a.name), &q).map(|sc| (sc.0, a)))
        .collect();
    best.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    for (score, a) in best.into_iter().take(MAX_ARTISTS) {
        out.push(Match {
            id: format!("artist:{}", a.id),
            text: a.name.clone(),
            subtext: i18n::tr("Artist").to_string(),
            icon: "view-media-artist",
            relevance: relevance(score) * 0.9,
            kind: POSSIBLE,
            actions: Vec::new(),
        });
    }
    out
}

/// `textmatch` scores run from 5 000 (all the words) to about 11 600; KRunner wants 0 to 1.
fn relevance(score: u32) -> f64 {
    (f64::from(score) / 12_000.0).clamp(0.05, 0.99)
}

/// What a click on a match (or on one of its actions) means.
pub fn run_command(match_id: &str, action: &str) -> Option<Command> {
    let (kind, id) = match_id.split_once(':').unwrap_or((match_id, ""));
    Some(match (kind, action) {
        ("play", _) => Command::Play,
        ("pause", _) => Command::Pause,
        ("next", _) => Command::Next,
        ("previous", _) => Command::Previous,
        ("shuffle", _) => Command::ToggleShuffle,
        ("volume", _) => Command::Volume(id.parse::<f32>().ok().filter(|v| v.is_finite())?.clamp(0.0, 100.0) / 100.0),
        ("song", "queue") => Command::QueueSong(id.to_string()),
        ("song", _) => Command::PlaySong(id.to_string()),
        ("album", "open") => Command::OpenAlbum(id.to_string()),
        ("album", _) => Command::PlayAlbum(id.to_string()),
        ("artist", _) => Command::OpenArtist(id.to_string()),
        ("search", _) if !id.trim().is_empty() => Command::Search(id.to_string()),
        _ => return None,
    })
}

/// What the app shares with the bus thread: the library to search.
#[derive(Default)]
pub struct Shared {
    pub library: Option<Arc<LibrarySnapshot>>,
}

/// The `.desktop` file that tells KRunner about the runner.
pub fn desktop_file() -> String {
    // (Plasma shows the comment and the syntax's description in its own language.)
    let comment = i18n::desktop_lines("Comment", "Control Vizamba and play songs, albums and artists from your library");
    let syntax = i18n::desktop_lines("X-Plasma-Runner-Syntax-Descriptions", "Search Vizamba for :q:");
    format!(
        "[Desktop Entry]\n\
     Name=Vizamba\n\
     {comment}\
     Icon=vizamba\n\
     Type=Service\n\
     X-KDE-ServiceTypes=Plasma/Runner\n\
     X-Plasma-API=DBus\n\
     X-Plasma-DBusRunner-Service=org.vizamba.krunner\n\
     X-Plasma-DBusRunner-Path=/runner\n\
     X-KDE-PluginInfo-Name=vizamba\n\
     X-KDE-PluginInfo-Version=1\n\
     X-Plasma-Runner-Syntaxes=!vz :q:\n\
     {syntax}"
    )
}

#[cfg(target_os = "linux")]
pub use linux::Runner;

#[cfg(not(target_os = "linux"))]
pub struct Runner;

#[cfg(not(target_os = "linux"))]
impl Runner {
    pub fn start(_shared: Arc<Mutex<Shared>>, _on_command: impl Fn(Command) + Send + Sync + 'static) -> Result<Self, String> {
        Err(i18n::tr("KRunner is for KDE on Linux").to_string())
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::collections::HashMap;
    use zbus::zvariant::{OwnedValue, Value};

    /// The bus name and path KRunner is told to ask (see `desktop_file`).
    const SERVICE: &str = "org.vizamba.krunner";
    const PATH: &str = "/runner";

    type MatchRow = (String, String, String, i32, f64, HashMap<String, OwnedValue>);

    struct Interface {
        shared: Arc<Mutex<Shared>>,
        on_command: Box<dyn Fn(Command) + Send + Sync>,
    }

    fn owned(value: impl Into<Value<'static>>) -> Option<OwnedValue> {
        OwnedValue::try_from(value.into()).ok()
    }

    #[zbus::interface(name = "org.kde.krunner1")]
    impl Interface {
        /// The extra actions a match can offer (shown as small buttons next to it).
        fn actions(&self) -> Vec<(String, String, String)> {
            vec![
                ("queue".to_string(), i18n::tr("Add to the queue").to_string(), "media-playlist-append".to_string()),
                ("open".to_string(), i18n::tr("Open in Vizamba").to_string(), "document-open".to_string()),
            ]
        }

        #[zbus(name = "Match")]
        fn match_query(&self, query: String) -> Vec<MatchRow> {
            let library = self.shared.lock().ok().and_then(|s| s.library.clone());
            let empty = (Vec::new(), Vec::new(), Vec::new());
            let (songs, albums, artists) = match &library {
                Some(l) => (l.songs.as_slice(), l.albums.as_slice(), l.artists.as_slice()),
                None => (empty.0.as_slice(), empty.1.as_slice(), empty.2.as_slice()),
            };
            search(songs, albums, artists, &query)
                .into_iter()
                .map(|m| {
                    let mut properties = HashMap::new();
                    if let Some(v) = owned(m.subtext.clone()) {
                        properties.insert("subtext".to_string(), v);
                    }
                    if let Some(v) = owned("Vizamba".to_string()) {
                        properties.insert("category".to_string(), v);
                    }
                    let actions: Vec<String> = m.actions.iter().map(|a| a.to_string()).collect();
                    if let Some(v) = owned(actions) {
                        properties.insert("actions".to_string(), v);
                    }
                    (m.id, m.text, m.icon.to_string(), m.kind, m.relevance, properties)
                })
                .collect()
        }

        fn run(&self, match_id: String, action_id: String) {
            if let Some(command) = run_command(&match_id, &action_id) {
                (self.on_command)(command);
            }
        }
    }

    /// The running runner: the connection must stay alive for KRunner to find it.
    pub struct Runner {
        _connection: zbus::blocking::Connection,
    }

    impl Runner {
        pub fn start(shared: Arc<Mutex<Shared>>, on_command: impl Fn(Command) + Send + Sync + 'static) -> Result<Self, String> {
            let connection = zbus::blocking::connection::Builder::session()
                .and_then(|b| b.name(SERVICE))
                .and_then(|b| b.serve_at(PATH, Interface { shared, on_command: Box::new(on_command) }))
                .and_then(|b| b.build())
                .map_err(|e| e.to_string())?;
            install_desktop_file();
            Ok(Self { _connection: connection })
        }
    }

    /// Put the `.desktop` file where KRunner looks (`$XDG_DATA_HOME/krunner/dbusplugins`), when it is not there as it should be.
    fn install_desktop_file() {
        let base = std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share")));
        let Some(base) = base else { return };
        let dir = base.join("krunner/dbusplugins");
        // The entry from when the program was called SoundEra.
        let _ = std::fs::remove_file(dir.join("soundera.desktop"));
        let file = dir.join("vizamba.desktop");
        let want = desktop_file();
        if std::fs::read_to_string(&file).is_ok_and(|have| have == want) {
            return;
        }
        if std::fs::create_dir_all(&dir).is_ok() {
            let _ = std::fs::write(&file, want);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: &str, title: &str, artist: &str) -> Song {
        serde_json::from_str(&format!(r#"{{"id":"{id}","title":"{title}","artist":"{artist}","album":"Some Album"}}"#)).unwrap()
    }
    fn album(id: &str, name: &str) -> Album {
        serde_json::from_str(&format!(r#"{{"id":"{id}","name":"{name}","artist":"Someone"}}"#)).unwrap()
    }
    fn artist(id: &str, name: &str) -> Artist {
        serde_json::from_str(&format!(r#"{{"id":"{id}","name":"{name}"}}"#)).unwrap()
    }

    #[test]
    fn typing_in_another_alphabet_does_not_crash_the_runner() {
        // Text where byte 4, 5 or 6 falls inside a letter.
        for q in ["Gülşen", "çalış", "café", "Кино", "abcşx", "queuş x"] {
            assert_eq!(library_words(q), q);
        }
        assert_eq!(library_words("play Gülşen"), "Gülşen");
    }

    #[test]
    fn transport_words_are_commands() {
        assert_eq!(command_for("play").map(|c| c.0), Some(Command::Play));
        assert_eq!(command_for("  Pause ").map(|c| c.0), Some(Command::Pause));
        assert_eq!(command_for("skip").map(|c| c.0), Some(Command::Next));
        assert_eq!(command_for("prev").map(|c| c.0), Some(Command::Previous));
        assert_eq!(command_for("shuffle").map(|c| c.0), Some(Command::ToggleShuffle));
        assert_eq!(command_for("volume 40").map(|c| c.0), Some(Command::Volume(0.4)));
        assert_eq!(command_for("vol 100%").map(|c| c.0), Some(Command::Volume(1.0)));
        assert_eq!(command_for("volume 140"), None);
        assert_eq!(command_for("play something"), None, "a name after play is a search");
    }

    #[test]
    fn a_command_is_the_only_result() {
        let songs = vec![song("1", "Play That Funky Music", "Wild Cherry")];
        let found = search(&songs, &[], &[], "play");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, "play");
        assert_eq!(found[0].kind, 100);
    }

    #[test]
    fn songs_albums_and_artists_are_found_by_name_in_any_case_and_accent() {
        let songs = vec![song("1", "Café del Mar", "Energy 52"), song("2", "Another", "Someone Else")];
        let albums = vec![album("a1", "Cafe Sessions")];
        let artists = vec![artist("r1", "Cafe Tacvba")];
        let found = search(&songs, &albums, &artists, "play CAFÉ");
        let ids: Vec<&str> = found.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["song:1", "album:a1", "artist:r1"]);
        assert!(found.iter().all(|m| (0.0..=1.0).contains(&m.relevance)));
    }

    #[test]
    fn too_short_a_search_finds_nothing_and_lists_are_capped() {
        let songs: Vec<Song> = (0..20).map(|i| song(&i.to_string(), &format!("Echo {i}"), "Band")).collect();
        assert!(search(&songs, &[], &[], "e").is_empty());
        assert_eq!(search(&songs, &[], &[], "echo").len(), MAX_SONGS);
    }

    #[test]
    fn the_match_type_is_a_signed_int_as_krunner_expects() {
        // KRunner's reply signature is a(sssida{sv}): the type is `i`, not `u` (a `u` makes KRunner drop every result).
        let kind: i32 = search(&[], &[], &[], "pause")[0].kind;
        assert_eq!(kind, EXACT);
    }

    #[test]
    fn the_bang_trigger_searches_vizamba_and_still_takes_commands() {
        let songs = [song("1", "Blue Hour", "Nova")];
        let found = search(&songs, &[], &[], "!vz blue");
        assert_eq!(found[0].id, "search:blue", "the search entry comes first");
        assert!(found.iter().any(|m| m.id == "song:1"), "the songs follow");
        assert_eq!(run_command("search:blue", ""), Some(Command::Search("blue".to_string())));
        assert_eq!(search(&songs, &[], &[], "!SE pause")[0].id, "pause", "a command after the trigger is a command");
        assert_eq!(search(&songs, &[], &[], "!vz").len(), 1, "the trigger alone is a hint");
        assert!(search(&songs, &[], &[], "!sea blue").is_empty(), "another word is not the trigger");
        assert_eq!(search(&songs, &[], &[], "!se").len(), 1, "the trigger of the old name is still understood");
    }

    #[test]
    fn run_ids_come_back_as_commands() {
        assert_eq!(run_command("song:7", ""), Some(Command::PlaySong("7".into())));
        assert_eq!(run_command("song:7", "queue"), Some(Command::QueueSong("7".into())));
        assert_eq!(run_command("album:9", ""), Some(Command::PlayAlbum("9".into())));
        assert_eq!(run_command("album:9", "open"), Some(Command::OpenAlbum("9".into())));
        assert_eq!(run_command("artist:3", ""), Some(Command::OpenArtist("3".into())));
        assert_eq!(run_command("volume:35", ""), Some(Command::Volume(0.35)));
        // Any program on the session bus can call this.
        assert_eq!(run_command("volume:nan", ""), None);
        assert_eq!(run_command("nonsense", ""), None);
    }

    #[test]
    fn the_desktop_file_names_the_bus_service() {
        let f = desktop_file();
        assert!(f.contains("X-Plasma-DBusRunner-Service=org.vizamba.krunner"));
        assert!(f.contains("X-Plasma-API=DBus"));
        // Every line is a key at its start, and the texts are there in English and in the other languages.
        assert!(f.lines().skip(1).all(|l| l.split_once('=').is_some_and(|(k, v)| !k.is_empty() && !k.starts_with(' ') && !v.is_empty())), "{f}");
        assert!(f.contains("\nComment=Control Vizamba") && f.contains("\nComment[tr]=") && f.contains("\nX-Plasma-Runner-Syntax-Descriptions[de]="));
        // `:q:` is where Plasma puts what was typed, and a comma would start the description of another syntax.
        let described: Vec<&str> = f.lines().filter(|l| l.starts_with("X-Plasma-Runner-Syntax-Descriptions")).collect();
        assert!(described.iter().all(|l| l.contains(":q:") && !l.contains(',')), "{described:?}");
    }

    #[test]
    fn what_is_shown_is_translated_and_what_is_typed_is_not() {
        let _one_at_a_time = i18n::tests::LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        i18n::set(i18n::Language::Turkish);
        let found = search(&[], &[], &[], "shuffle");
        let hint = search(&[], &[], &[], "!se blue");
        i18n::set(i18n::Language::English);
        assert_eq!((found[0].id.as_str(), found[0].text.as_str()), ("shuffle", "Karıştırmayı aç veya kapat"));
        assert_eq!((hint[0].id.as_str(), hint[0].text.as_str()), ("search:blue", "Vizamba'da ara: “blue”"));
    }
}
