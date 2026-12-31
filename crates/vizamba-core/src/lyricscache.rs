//! Lyrics kept as files: one per song, with times and words; and a note for a song that had none.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use crate::subsonic::{LyricLine, Lyrics, WordTime};

const NONE_DAYS: i64 = 7;

fn safe(key: &str) -> String {
    crate::download::safe_file_stem(key)
}

fn path(dir: &Path, key: &str, ext: &str) -> PathBuf {
    dir.join(format!("{}.{ext}", safe(key)))
}

pub fn save_lyrics(dir: &Path, key: &str, lyrics: &Lyrics) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let lines: Vec<Value> = lyrics.lines.iter().map(|l| json!({"t": l.start_ms, "x": l.text, "w": l.words.iter().map(|w| json!([w.at_ms, w.at_char])).collect::<Vec<_>>()})).collect();
    let doc = json!({"synced": lyrics.synced, "lines": lines});
    let tmp = path(dir, key, "json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(&doc).map_err(std::io::Error::other)?)?;
    std::fs::rename(tmp, path(dir, key, "json"))?;
    let _ = std::fs::remove_file(path(dir, key, "none"));
    Ok(())
}

pub fn load_lyrics(dir: &Path, key: &str) -> Option<Lyrics> {
    let doc: Value = serde_json::from_slice(&std::fs::read(path(dir, key, "json")).ok()?).ok()?;
    let lines: Vec<LyricLine> = doc["lines"]
        .as_array()?
        .iter()
        .map(|l| LyricLine {
            start_ms: l["t"].as_i64(),
            text: l["x"].as_str().unwrap_or("").to_string(),
            words: l["w"].as_array().map(|w| w.iter().filter_map(|p| Some(WordTime { at_ms: p[0].as_i64()?, at_char: p[1].as_u64()? as usize })).collect()).unwrap_or_default(),
        })
        .collect();
    (!lines.is_empty()).then_some(Lyrics { synced: doc["synced"].as_bool().unwrap_or(false), lines })
}

pub fn mark_none(dir: &Path, key: &str, now_ms: i64) {
    if std::fs::create_dir_all(dir).is_ok() {
        let _ = std::fs::write(path(dir, key, "none"), now_ms.to_string());
    }
}

pub fn recently_none(dir: &Path, key: &str, now_ms: i64) -> bool {
    std::fs::read_to_string(path(dir, key, "none")).ok().and_then(|t| t.trim().parse::<i64>().ok()).is_some_and(|at| now_ms - at < NONE_DAYS * 24 * 3600 * 1000)
}

/// Everything that was fetched; what the user took away from a song (`lyricsmarks`) is theirs and stays.
pub fn forget_all(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for path in entries.flatten().map(|e| e.path()) {
        if path.extension().is_some_and(|x| x == "json" || x == "none" || x == "tmp") {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// What was fetched for one song.
pub fn forget(dir: &Path, key: &str) {
    for ext in ["json", "none"] {
        let _ = std::fs::remove_file(path(dir, key, ext));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("sg-online-{}-{name}", std::process::id()))
    }

    #[test]
    fn lyrics_are_kept_and_read_back_with_their_times_and_words() {
        let dir = temp("lyrics");
        let lyrics = Lyrics {
            synced: true,
            lines: vec![
                LyricLine { start_ms: Some(1000), text: "Hello".into(), words: vec![WordTime { at_ms: 1000, at_char: 0 }, WordTime { at_ms: 1400, at_char: 3 }] },
                LyricLine { start_ms: None, text: "plain".into(), words: Vec::new() },
            ],
        };
        save_lyrics(&dir, "song/1", &lyrics).unwrap();
        assert_eq!(load_lyrics(&dir, "song/1"), Some(lyrics));
        assert_eq!(load_lyrics(&dir, "other"), None);
        forget_all(&dir);
        assert_eq!(load_lyrics(&dir, "song/1"), None);
    }

    #[test]
    fn a_miss_is_remembered_for_a_week_and_forgotten_when_lyrics_arrive() {
        let dir = temp("none");
        assert!(!recently_none(&dir, "a", 1_000_000));
        mark_none(&dir, "a", 1_000_000);
        assert!(recently_none(&dir, "a", 1_000_000 + 6 * 24 * 3600 * 1000));
        assert!(!recently_none(&dir, "a", 1_000_000 + 8 * 24 * 3600 * 1000));
        save_lyrics(&dir, "a", &Lyrics { synced: false, lines: vec![LyricLine { start_ms: None, text: "x".into(), words: Vec::new() }] }).unwrap();
        assert!(!recently_none(&dir, "a", 1_000_000));
        forget_all(&dir);
    }
}
