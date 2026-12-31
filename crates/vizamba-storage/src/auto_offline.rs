//! What is kept offline by rule (favourites, chosen playlists, the newest albums), within a size: worked out here, the same
//! for both apps.

use std::collections::HashSet;

use crate::model::OfflineAlbum;

/// The records made by rules start with this (a record the user made never does).
pub const AUTO: &str = "auto:";

/// One thing a rule wants kept: its record's id (without [`AUTO`]) and name, and its songs (id, file suffix, bytes).
pub struct Wanted {
    pub id: String,
    pub name: String,
    pub songs: Vec<(String, Option<String>, u64)>,
}

/// The albums the newest-albums rule keeps now, from the records.
pub fn newest_kept(records: &[OfflineAlbum]) -> Vec<String> {
    records.iter().filter_map(|o| o.id.strip_prefix(AUTO)?.strip_prefix("newest:").map(str::to_string)).collect()
}

/// The records for what the rules want, in order, until `most_bytes` is reached (0: no limit). A song counts once.
pub fn records(wanted: Vec<Wanted>, most_bytes: u64) -> Vec<OfflineAlbum> {
    let mut used = 0u64;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut full = false;
    for w in wanted {
        let mut songs = Vec::new();
        for (id, suffix, bytes) in w.songs {
            if !seen.contains(&id) {
                if full || most_bytes > 0 && used.saturating_add(bytes) > most_bytes {
                    full = true;
                    continue;
                }
                used = used.saturating_add(bytes);
                seen.insert(id.clone());
            }
            songs.push((id, suffix));
        }
        if !songs.is_empty() {
            out.push(OfflineAlbum { id: format!("{AUTO}{}", w.id), name: w.name, songs });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wanted(id: &str, songs: &[(&str, u64)]) -> Wanted {
        Wanted { id: id.into(), name: id.into(), songs: songs.iter().map(|(s, b)| (s.to_string(), None, *b)).collect() }
    }

    #[test]
    fn what_the_newest_rule_keeps_is_found_again_in_its_records() {
        let r = records(vec![wanted("favourites", &[("a", 1)]), wanted("newest:x", &[("b", 1)]), wanted("newest:y", &[("c", 1)])], 0);
        assert_eq!(newest_kept(&r), ["x", "y"]);
    }

    #[test]
    fn rules_keep_in_order_until_the_room_is_full() {
        let r = records(vec![wanted("favourites", &[("a", 4), ("b", 4)]), wanted("newest:x", &[("a", 4), ("c", 4)])], 8);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].id, "auto:favourites");
        assert_eq!(r[0].songs.len(), 2);
        assert_eq!(r[1].songs, vec![("a".to_string(), None)], "a song counted already stays; nothing new fits");
        assert_eq!(records(vec![wanted("favourites", &[("a", 100)])], 0).len(), 1, "0 is no limit");
        assert!(records(vec![wanted("favourites", &[("a", 100)])], 8).is_empty());
    }
}
