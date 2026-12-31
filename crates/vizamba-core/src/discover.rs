//! Finding music: radio from similar songs, the "Made for you" playlists a ListenBrainz plugin makes on the server, and
//! share links. The same code runs on the computer and the phone; the parts that need no network are plain functions so
//! they can be tested with canned answers.

use crate::subsonic::{Client, Error};
use serde_json::Value;
use vizamba_storage::model::{Playlist, Song};

// ---- radio ----

/// How many songs a radio asks the server for, and the most it queues.
pub const RADIO_SIZE: usize = 50;

/// What a radio starts from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seed {
    Song,
    Album,
    Artist,
}

/// One way of asking the server for similar songs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// OpenSubsonic `getSonicSimilarTracks`: the songs sound alike (a song only).
    Sonic,
    /// `getSimilarSongs`: any id.
    Similar,
    /// `getSimilarSongs2`: an artist's id.
    SimilarArtist,
}

/// The questions to try, in order, until one gives songs: a server that announced `sonicSimilarity` is asked about a song's
/// sound first; the rest go to the legacy calls, the artist call first for an artist.
pub fn asks(seed: Seed, sonic: bool) -> Vec<Ask> {
    match seed {
        Seed::Song if sonic => vec![Ask::Sonic, Ask::Similar],
        Seed::Song | Seed::Album => vec![Ask::Similar],
        Seed::Artist => vec![Ask::SimilarArtist, Ask::Similar],
    }
}

/// Whether the extension list says the server can find songs by their sound.
pub fn has_sonic(extensions: &[String]) -> bool {
    extensions.iter().any(|e| e == "sonicSimilarity")
}

pub fn parse_extensions(r: &Value) -> Vec<String> {
    r.get("openSubsonicExtensions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|e| e.get("name").and_then(Value::as_str).map(str::to_string))
        .collect()
}

fn songs_of(list: Option<&Value>) -> Vec<Song> {
    // A song the server describes oddly is left out, never the whole answer.
    list.and_then(Value::as_array).into_iter().flatten().filter_map(|s| serde_json::from_value(s.clone()).ok()).collect()
}

/// `getSimilarSongs` and `getSimilarSongs2`. Servers with nothing to say send an empty object, or no key at all.
pub fn parse_similar(r: &Value) -> Result<Vec<Song>, Error> {
    let part = r.get("similarSongs2").or_else(|| r.get("similarSongs"));
    Ok(songs_of(part.and_then(|p| p.get("song"))))
}

/// `getSonicSimilarTracks`: `sonicMatch` (the spec's name; `sonicMatches` is accepted too), each wrapping the song in `entry`.
pub fn parse_sonic(r: &Value) -> Result<Vec<Song>, Error> {
    let list = r.get("sonicMatch").or_else(|| r.get("sonicMatches")).and_then(Value::as_array);
    Ok(list.into_iter().flatten().filter_map(|m| serde_json::from_value(m.get("entry")?.clone()).ok()).collect())
}

/// Ask the server, one way after another, for songs like `id`; the first answer with songs wins. A way that fails is tried
/// past; only when every way failed is the last error given. No songs at all is `Ok` and empty.
pub async fn find_similar(client: &Client, seed: Seed, id: &str, sonic: bool, count: u32) -> Result<Vec<Song>, Error> {
    let mut failure = None;
    for ask in asks(seed, sonic) {
        let answer = match ask {
            Ask::Sonic => client.sonic_similar(id, count).await,
            Ask::Similar => client.similar_songs(id, count, false).await,
            Ask::SimilarArtist => client.similar_songs(id, count, true).await,
        };
        match answer {
            Ok(songs) if !songs.is_empty() => return Ok(songs),
            Ok(_) => {}
            Err(e) => failure = Some(e),
        }
    }
    match failure {
        Some(e) => Err(e),
        None => Ok(Vec::new()),
    }
}

/// The queue of a radio: the `seed` songs first, then what the server found, without repeats, without what is avoided and
/// without songs of this device (the server cannot have meant them), at most `RADIO_SIZE` in all. `None` when nothing similar is
/// left: the caller says so instead of replacing the queue with the seed alone. A seed stays even if it is avoided: it was
/// chosen by hand.
pub fn radio_queue(seed: Vec<Song>, found: Vec<Song>, avoided: &dyn Fn(&Song) -> bool) -> Option<Vec<Song>> {
    let mut seen: std::collections::HashSet<String> = seed.iter().map(|s| s.id.clone()).collect();
    let similar: Vec<Song> = found.into_iter().filter(|s| !vizamba_storage::is_local(&s.id) && !avoided(s) && seen.insert(s.id.clone())).collect();
    if similar.is_empty() {
        return None;
    }
    Some(seed.into_iter().chain(similar).take(RADIO_SIZE).collect())
}

// ---- Made for you ----

/// The playlists a ListenBrainz plugin makes (for Navidrome, "ListenBrainz Daily Jams", "ListenBrainz Weekly Jams" and
/// "ListenBrainz Weekly Exploration"; ListenBrainz itself names them "Daily Jams for …"), in the order they are shown.
const TITLES: [&str; 5] = ["daily jams", "weekly jams", "weekly exploration", "top discoveries", "top missed recordings"];

/// Where a playlist stands among those: lower comes first. `None` when it is not one of them.
fn made_for_you_rank(p: &Playlist) -> Option<usize> {
    if crate::mixes::is_mix(p) {
        return None;
    }
    let name = p.name.trim().to_lowercase();
    // The plugin's own prefix, then the title; a bare ListenBrainz title is the service's own.
    let bare = name.strip_prefix("listenbrainz").map(|rest| rest.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '-' | '–' | '—')));
    let title_rank = |text: &str| TITLES.iter().position(|t| text.strip_prefix(t).is_some_and(|rest| !rest.chars().next().is_some_and(char::is_alphanumeric)));
    if let Some(rank) = title_rank(bare.unwrap_or(&name)) {
        return Some(rank);
    }
    let commented = p.comment.as_deref().is_some_and(|c| c.to_lowercase().contains("listenbrainz"));
    if bare.is_some() || commented {
        return Some(TITLES.len());
    }
    None
}

/// Whether a playlist is one the ListenBrainz plugin made for `me` (never Vizamba's own mixes, never someone else's).
pub fn is_made_for_you(p: &Playlist, me: &str) -> bool {
    made_for_you_rank(p).is_some() && p.owner.as_deref().is_none_or(|o| me.is_empty() || o.eq_ignore_ascii_case(me))
}

/// The name a "Made for you" tile shows: the plugin's "ListenBrainz " in front is left off (the row says what it is), the rest
/// stays. A name that is only "ListenBrainz" is kept whole.
pub fn made_for_you_name(p: &Playlist) -> (String, bool) {
    let name = p.name.trim();
    // Cut from the name itself: a lower-cased copy need not be as long, byte for byte.
    const PLUGIN: &str = "listenbrainz";
    match name.get(..PLUGIN.len()).filter(|p| p.eq_ignore_ascii_case(PLUGIN)).map(|p| &name[p.len()..]) {
        Some(rest) => {
            let short = rest.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '-' | '–' | '—')).trim();
            if short.is_empty() { (name.to_string(), false) } else { (short.to_string(), true) }
        }
        None => (name.to_string(), false),
    }
}

/// The "Made for you" playlists among `playlists`: Daily Jams, Weekly Jams, Weekly Exploration, then the rest by name.
pub fn made_for_you<'a>(playlists: &'a [Playlist], me: &str) -> Vec<&'a Playlist> {
    let mut found: Vec<(usize, &Playlist)> = playlists.iter().filter(|p| is_made_for_you(p, me)).filter_map(|p| Some((made_for_you_rank(p)?, p))).collect();
    found.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.to_lowercase().cmp(&b.1.name.to_lowercase())));
    found.into_iter().map(|(_, p)| p).collect()
}

// ---- shares ----

/// A link the server made for something, to give to a person who has no Vizamba.
#[derive(Debug, Clone, PartialEq)]
pub struct Share {
    pub id: String,
    pub url: String,
}

pub fn parse_shares(r: &Value) -> Vec<Share> {
    r.pointer("/shares/share")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let text = |k: &str| s.get(k).and_then(Value::as_str).map(str::to_string);
            Some(Share { id: text("id")?, url: text("url")? })
        })
        .collect()
}

/// Why a share did not work, in the terms the notice needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShareFailure {
    /// The server cannot share (the feature is off, or it does not have it).
    Unsupported,
    /// The user may not share.
    Denied,
    /// Anything else, with what went wrong.
    Other(String),
}

/// Sort a failed share call. Navidrome answers the share methods with HTTP 501 (or 404) when sharing is off; other servers say
/// it in the Subsonic error (code 0, 30, 40 or 70, or words like "not implemented").
pub fn share_failure(e: &Error) -> ShareFailure {
    match e {
        Error::Http(h) => match h.status().map(|s| s.as_u16()) {
            Some(501 | 404 | 405) => ShareFailure::Unsupported,
            Some(401 | 403) => ShareFailure::Denied,
            _ => ShareFailure::Other(e.to_string()),
        },
        Error::Api { code, message } => {
            let m = message.to_lowercase();
            if ["not implemented", "not supported", "unsupported", "disabled", "not enabled", "unknown method", "not available"].iter().any(|w| m.contains(w)) {
                ShareFailure::Unsupported
            } else if *code == 50 || m.contains("not authorized") || m.contains("not allowed") || m.contains("permission") {
                ShareFailure::Denied
            } else {
                ShareFailure::Other(message.clone())
            }
        }
        Error::LocalId => ShareFailure::Other(e.to_string()),
        _ => ShareFailure::Other(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn song(id: &str) -> Song {
        serde_json::from_value(json!({ "id": id, "title": format!("Song {id}") })).unwrap()
    }

    fn playlist(name: &str, owner: Option<&str>, comment: Option<&str>) -> Playlist {
        Playlist { id: name.into(), name: name.into(), song_count: Some(10), duration: None, owner: owner.map(Into::into), cover_art: None, comment: comment.map(Into::into) }
    }

    #[test]
    fn the_extension_list_says_whether_sound_can_be_asked_about() {
        let r = json!({ "status": "ok", "openSubsonicExtensions": [ { "name": "songLyrics", "versions": [1] }, { "name": "sonicSimilarity", "versions": [1] } ] });
        let names = parse_extensions(&r);
        assert_eq!(names, ["songLyrics", "sonicSimilarity"]);
        assert!(has_sonic(&names));
        assert!(!has_sonic(&parse_extensions(&json!({ "status": "ok" }))));
        assert!(!has_sonic(&[]));
    }

    #[test]
    fn similar_songs_are_read_from_either_call_and_nothing_is_not_an_error() {
        let two = json!({ "similarSongs2": { "song": [ { "id": "a", "title": "A" }, { "id": "b", "title": "B", "artist": "X" } ] } });
        assert_eq!(parse_similar(&two).unwrap().iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        let one = json!({ "similarSongs": { "song": [ { "id": "c", "title": "C" } ] } });
        assert_eq!(parse_similar(&one).unwrap().len(), 1);
        // Navidrome with nothing to say: an empty object, or no key at all.
        assert!(parse_similar(&json!({ "similarSongs2": {} })).unwrap().is_empty());
        assert!(parse_similar(&json!({})).unwrap().is_empty());
        // A song without an id is left out, the others stay.
        let odd = json!({ "similarSongs2": { "song": [ { "title": "no id" }, { "id": "d", "title": "D" } ] } });
        assert_eq!(parse_similar(&odd).unwrap().len(), 1);
    }

    #[test]
    fn sonic_matches_unwrap_the_entry() {
        let r = json!({ "sonicMatch": [ { "entry": { "id": "s1", "title": "One" }, "similarity": 0.9 }, { "entry": { "id": "s2", "title": "Two" }, "similarity": 0.5 } ] });
        assert_eq!(parse_sonic(&r).unwrap().iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["s1", "s2"]);
        assert!(parse_sonic(&json!({})).unwrap().is_empty());
    }

    #[test]
    fn the_questions_follow_what_the_server_can_do() {
        assert_eq!(asks(Seed::Song, true), [Ask::Sonic, Ask::Similar]);
        assert_eq!(asks(Seed::Song, false), [Ask::Similar]);
        assert_eq!(asks(Seed::Album, true), [Ask::Similar], "sound is asked about songs only");
        assert_eq!(asks(Seed::Artist, false), [Ask::SimilarArtist, Ask::Similar]);
    }

    #[test]
    fn a_radio_starts_with_its_seed_and_leaves_out_repeats_avoided_and_local_songs() {
        let found = vec![song("a"), song("seed"), song("b"), song("a"), song("c"), song("local:x")];
        let avoided = |s: &Song| s.id == "c";
        let queue = radio_queue(vec![song("seed")], found, &avoided).unwrap();
        assert_eq!(queue.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["seed", "a", "b"]);
    }

    #[test]
    fn a_radio_with_nothing_similar_left_is_none_not_the_seed_alone() {
        assert!(radio_queue(vec![song("seed")], vec![], &|_| false).is_none());
        assert!(radio_queue(vec![song("seed")], vec![song("seed"), song("bad")], &|s| s.id == "bad").is_none());
        // An album or artist radio has no seed: just the songs.
        assert_eq!(radio_queue(vec![], vec![song("a")], &|_| false).unwrap().len(), 1);
    }

    #[test]
    fn a_radio_is_no_longer_than_the_most_it_queues() {
        let many: Vec<Song> = (0..200).map(|i| song(&format!("s{i}"))).collect();
        assert_eq!(radio_queue(vec![song("seed")], many, &|_| false).unwrap().len(), RADIO_SIZE);
    }

    #[test]
    fn the_listenbrainz_playlists_are_told_by_their_names() {
        let yes = [
            "ListenBrainz Daily Jams",
            "ListenBrainz Weekly Jams",
            "listenbrainz weekly exploration",
            "Daily Jams for me, 2026-01-22 Thu",
            "Weekly Exploration for me, week of 2026-01-19 Mon",
            "ListenBrainz: Top Discoveries of 2025",
            "  ListenBrainz - Something Else  ",
        ];
        for name in yes {
            assert!(is_made_for_you(&playlist(name, Some("me"), None), "me"), "{name}");
        }
        let no = ["Road trip", "Daily Jammers", "My weekly jams", "Today's playlist 2026-01-22", ""];
        for name in no {
            assert!(!is_made_for_you(&playlist(name, Some("me"), None), "me"), "{name}");
        }
    }

    #[test]
    fn a_comment_that_names_listenbrainz_marks_a_playlist_too() {
        assert!(is_made_for_you(&playlist("Fresh finds", Some("me"), Some("Generated by ListenBrainz")), "me"));
        assert!(!is_made_for_you(&playlist("Fresh finds", Some("me"), Some("my own")), "me"));
    }

    #[test]
    fn vizambas_own_mixes_and_other_peoples_playlists_are_not_made_for_you() {
        let mix = playlist("ListenBrainz Daily Jams", Some("me"), Some(crate::mixes::MARK_TODAY));
        assert!(!is_made_for_you(&mix, "me"));
        assert!(!is_made_for_you(&playlist("ListenBrainz Daily Jams", Some("bob"), None), "me"));
        assert!(is_made_for_you(&playlist("ListenBrainz Daily Jams", Some("ME"), None), "me"), "the name's case does not matter");
        assert!(is_made_for_you(&playlist("ListenBrainz Daily Jams", None, None), "me"), "a server that names no owner");
    }

    #[test]
    fn made_for_you_is_listed_daily_weekly_exploration_then_the_rest() {
        let all = vec![
            playlist("Road trip", Some("me"), None),
            playlist("ListenBrainz Weekly Exploration", Some("me"), None),
            playlist("ListenBrainz Zeta", Some("me"), None),
            playlist("ListenBrainz Daily Jams", Some("me"), None),
            playlist("ListenBrainz Alpha", Some("me"), None),
            playlist("ListenBrainz Weekly Jams", Some("me"), None),
        ];
        let names: Vec<&str> = made_for_you(&all, "me").iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["ListenBrainz Daily Jams", "ListenBrainz Weekly Jams", "ListenBrainz Weekly Exploration", "ListenBrainz Alpha", "ListenBrainz Zeta"]);
        assert!(made_for_you(&all[..1], "me").is_empty());
    }

    #[test]
    fn a_made_for_you_tile_drops_the_plugins_prefix_from_its_name() {
        let name = |n: &str| made_for_you_name(&playlist(n, None, None));
        assert_eq!(name("ListenBrainz Daily Jams"), ("Daily Jams".to_string(), true));
        assert_eq!(name("listenbrainz: Weekly Exploration"), ("Weekly Exploration".to_string(), true));
        assert_eq!(name("Daily Jams for me, 2026-01-22 Thu"), ("Daily Jams for me, 2026-01-22 Thu".to_string(), false));
        assert_eq!(name("ListenBrainz"), ("ListenBrainz".to_string(), false));
    }

    #[test]
    fn a_name_whose_letters_change_size_in_lower_case_is_cut_in_the_right_place() {
        let name = |n: &str| made_for_you_name(&playlist(n, None, None));
        // "İ" is two bytes, its lower-case form three.
        assert_eq!(name("ListenBrainz İstanbul"), ("İstanbul".to_string(), true));
        let many = "İ".repeat(20);
        assert_eq!(name(&format!("ListenBrainz {many}")), (many.clone(), true));
        assert_eq!(name("Listé Brainz Jams"), ("Listé Brainz Jams".to_string(), false));
    }

    #[test]
    fn a_share_is_read_from_the_answer() {
        let r = json!({ "status": "ok", "shares": { "share": [ { "id": "sh1", "url": "https://music.example/share/abc", "username": "me", "entry": [] } ] } });
        assert_eq!(parse_shares(&r), [Share { id: "sh1".into(), url: "https://music.example/share/abc".into() }]);
        assert!(parse_shares(&json!({ "shares": {} })).is_empty());
        assert!(parse_shares(&json!({ "shares": { "share": [ { "id": "no url" } ] } })).is_empty());
    }

    #[test]
    fn a_failed_share_is_told_apart() {
        let api = |code: i64, message: &str| Error::Api { code, message: message.to_string() };
        assert_eq!(share_failure(&api(0, "Sharing is disabled")), ShareFailure::Unsupported);
        assert_eq!(share_failure(&api(0, "Not implemented")), ShareFailure::Unsupported);
        assert_eq!(share_failure(&api(30, "Incompatible Subsonic REST protocol version")), ShareFailure::Other("Incompatible Subsonic REST protocol version".into()));
        assert_eq!(share_failure(&api(50, "User is not authorized for the given operation")), ShareFailure::Denied);
        assert_eq!(share_failure(&api(70, "Data not found")), ShareFailure::Other("Data not found".into()));
        assert!(matches!(share_failure(&Error::LocalId), ShareFailure::Other(_)));
        assert!(matches!(share_failure(&Error::BadResponse("x".into())), ShareFailure::Other(_)));
    }
}
