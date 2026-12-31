use std::time::Duration;

use serde_json::Value;

use crate::subsonic::{lrc_time_ms, take_word_times, LyricLine, Lyrics, WordTime};

const API: &str = "https://lrclib.net/api";
const MAX_JSON: u64 = 2 * 1024 * 1024;
const DURATION_SLACK_S: f64 = 3.0;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("could not reach LRCLIB: {0}")]
    Network(String),
    #[error("LRCLIB answered with an error ({0})")]
    Status(u16),
    #[error("the answer was not understood: {0}")]
    Format(String),
}

/// The largest `[offset:]` that is honoured, in milliseconds (a day).
const MAX_OFFSET_MS: i64 = 24 * 60 * 60 * 1000;
/// The most times one line may be sung at. Each repeats the line's text, so without a limit a small file written by
/// anyone (LRCLIB is open to all) could take more memory than there is.
const MAX_STAMPS: usize = 64;

pub fn parse_lrc(text: &str) -> Vec<LyricLine> {
    let mut offset = 0i64;
    let mut lines: Vec<LyricLine> = Vec::new();
    for raw in text.lines() {
        let mut rest = raw.trim();
        let mut stamps: Vec<i64> = Vec::new();
        while rest.starts_with('[') {
            let Some(close) = rest.find(']') else { break };
            let tag = &rest[1..close];
            if let Some(ms) = lrc_time_ms(tag) {
                if stamps.len() < MAX_STAMPS {
                    stamps.push(ms);
                }
            } else if let Some(v) = tag.strip_prefix("offset:") {
                // A day either way at most: a wild value could only overflow the times.
                offset = v.trim().parse::<i64>().unwrap_or(0).clamp(-MAX_OFFSET_MS, MAX_OFFSET_MS);
            } else {
                break;
            }
            rest = &rest[close + 1..];
        }
        if stamps.is_empty() {
            continue;
        }
        let (words_text, words) = take_word_times(rest.trim_start());
        for ms in stamps {
            lines.push(LyricLine {
                start_ms: Some(ms),
                text: words_text.trim_end().to_string(),
                words: words.iter().map(|w| WordTime { at_ms: w.at_ms, ..*w }).collect(),
            });
        }
    }
    if offset != 0 {
        for line in &mut lines {
            line.start_ms = line.start_ms.map(|t| t.saturating_sub(offset));
            for w in &mut line.words {
                w.at_ms = w.at_ms.saturating_sub(offset);
            }
        }
    }
    lines.sort_by_key(|l| l.start_ms.unwrap_or(0));
    lines
}

fn plain_lines(text: &str) -> Vec<LyricLine> {
    text.lines().map(|l| LyricLine { start_ms: None, text: l.trim_end().to_string(), words: Vec::new() }).collect()
}

pub fn lyrics_of(entry: &Value) -> Option<Lyrics> {
    if entry["instrumental"].as_bool() == Some(true) {
        return None;
    }
    if let Some(synced) = entry["syncedLyrics"].as_str().filter(|s| !s.trim().is_empty()) {
        let lines = parse_lrc(synced);
        if lines.iter().any(|l| !l.text.trim().is_empty()) {
            return Some(Lyrics { synced: true, lines });
        }
    }
    let plain = entry["plainLyrics"].as_str().filter(|s| !s.trim().is_empty())?;
    Some(Lyrics { synced: false, lines: plain_lines(plain) })
}

fn simple(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

pub fn pick_best(json: &str, artist: &str, title: &str, duration_s: Option<u32>) -> Option<Lyrics> {
    let v: Value = serde_json::from_str(json).ok()?;
    let wanted = simple(artist);
    let wanted_title = simple(title);
    let mut candidates: Vec<(f64, Lyrics)> = Vec::new();
    for entry in v.as_array()? {
        let same_artist = entry["artistName"].as_str().map(simple).is_some_and(|a| !a.is_empty() && a == wanted);
        if !same_artist || wanted.is_empty() {
            continue;
        }
        if duration_s.is_none() && entry["trackName"].as_str().map(simple).is_none_or(|t| t != wanted_title) {
            continue;
        }
        let gap = match (duration_s, entry["duration"].as_f64()) {
            (Some(d), Some(e)) => (d as f64 - e).abs(),
            (Some(_), None) => f64::INFINITY,
            (None, _) => 0.0,
        };
        if gap > DURATION_SLACK_S {
            continue;
        }
        if let Some(lyrics) = lyrics_of(entry) {
            candidates.push((gap - if lyrics.synced { 0.5 } else { 0.0 }, lyrics));
        }
    }
    candidates.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).map(|c| c.1)
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(crate::artistinfo::USER_AGENT)
        .https_only(true)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
        .build()
        .unwrap_or_default()
}

async fn get(http: &reqwest::Client, path: &str, query: &[(&str, &str)]) -> Result<Option<String>, Error> {
    let url = url::Url::parse_with_params(&format!("{API}/{path}"), query).map_err(|e| Error::Format(e.to_string()))?;
    let response = http.get(url).send().await.map_err(|e| Error::Network(e.to_string()))?;
    if response.status().as_u16() == 404 {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(Error::Status(response.status().as_u16()));
    }
    let body = crate::net::read_capped(response, MAX_JSON).await.map_err(|_| Error::Format("too big".into()))?;
    Ok(Some(String::from_utf8_lossy(&body).to_string()))
}

pub async fn lookup(artist: &str, title: &str, album: Option<&str>, duration_s: Option<u32>) -> Result<Option<Lyrics>, Error> {
    if artist.trim().is_empty() || title.trim().is_empty() {
        return Ok(None);
    }
    let http = client();
    if let (Some(album), Some(duration)) = (album.filter(|a| !a.trim().is_empty()), duration_s) {
        let duration = duration.to_string();
        let found = get(&http, "get", &[("artist_name", artist), ("track_name", title), ("album_name", album), ("duration", duration.as_str())]).await?;
        if let Some(entry) = found.and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|e| lyrics_of(&e)) {
            return Ok(Some(entry));
        }
    }
    let found = get(&http, "search", &[("artist_name", artist), ("track_name", title)]).await?;
    Ok(found.and_then(|t| pick_best(&t, artist, title, duration_s)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wild_offset_neither_panics_nor_overflows() {
        for offset in ["-9223372036854775808", "9223372036854775807", "99999999999999999999"] {
            let lines = parse_lrc(&format!("[offset:{offset}]\n[00:01.00]one <00:01.50>two"));
            assert_eq!(lines.len(), 1, "{offset}");
            let start = lines[0].start_ms.unwrap();
            assert!(start.abs() <= 1_000 + MAX_OFFSET_MS, "{offset}: {start}");
        }
        assert_eq!(parse_lrc("[offset:500]\n[00:01.00]one")[0].start_ms, Some(500), "a normal offset still applies");
    }

    #[test]
    fn lrc_lines_with_several_stamps_tags_offsets_and_word_times_are_read() {
        let chorus = parse_lrc("[00:10.00][Chorus] la");
        assert_eq!(chorus[0].text, "[Chorus] la");
        let text = "[ar:Someone]\n[offset:+500]\n[00:10.00]First line\n[00:20.50][00:40.00]Chorus\n[00:30.00]\n[01:00.00]<01:00.00>Hel<01:00.40>lo\nplain junk\n";
        let lines = parse_lrc(text);
        let times: Vec<i64> = lines.iter().map(|l| l.start_ms.unwrap()).collect();
        assert_eq!(times, vec![9500, 20000, 29500, 39500, 59500]);
        assert_eq!(lines[1].text, "Chorus");
        assert_eq!(lines[2].text, "");
        assert_eq!(lines[4].text, "Hello");
        assert_eq!(lines[4].words.len(), 2);
        assert_eq!(lines[4].words[1].at_ms, 59900);
        assert!(parse_lrc("no stamps here").is_empty());
    }

    #[test]
    fn instrumental_empty_and_plain_only_entries_are_handled() {
        let v = |s: &str| serde_json::from_str::<Value>(s).unwrap();
        assert!(lyrics_of(&v(r#"{"instrumental":true,"syncedLyrics":"[00:01.00]x"}"#)).is_none());
        assert!(lyrics_of(&v(r#"{"syncedLyrics":"","plainLyrics":""}"#)).is_none());
        let plain = lyrics_of(&v(r#"{"plainLyrics":"one\ntwo"}"#)).unwrap();
        assert!(!plain.synced && plain.lines.len() == 2 && plain.lines[0].start_ms.is_none());
        let synced = lyrics_of(&v(r#"{"syncedLyrics":"[00:01.00]x","plainLyrics":"x"}"#)).unwrap();
        assert!(synced.synced);
    }

    #[test]
    fn the_search_result_must_be_the_same_artist_and_about_as_long() {
        let json = r#"[
            {"artistName":"Other Band","duration":200,"syncedLyrics":"[00:01.00]wrong"},
            {"artistName":"Daft Punk","duration":250,"plainLyrics":"too long"},
            {"artistName":"Daft Punk","duration":367,"plainLyrics":"plain"},
            {"artistName":"Daft Punk","duration":368,"syncedLyrics":"[00:01.00]right"}
        ]"#;
        let best = pick_best(json, "Daft Punk", "Get Lucky", Some(369)).unwrap();
        assert!(best.synced && best.lines[0].text == "right");
        assert!(pick_best(json, "Daft Punk", "Get Lucky", Some(100)).is_none());
        assert!(pick_best(json, "Nobody", "Get Lucky", Some(369)).is_none());
        assert!(pick_best("nope", "Daft Punk", "x", None).is_none());
        assert!(pick_best(json, "", "x", None).is_none());
        let loose = r#"[{"artistName":"","trackName":"Get Lucky","duration":300,"plainLyrics":"a"},{"artistName":"Steven Eve","trackName":"Get Lucky","duration":300,"plainLyrics":"b"},{"artistName":"Eve","trackName":"Other","duration":300,"plainLyrics":"c"},{"artistName":"Eve","trackName":"Get Lucky","duration":300,"plainLyrics":"d"}]"#;
        assert_eq!(pick_best(loose, "Eve", "Get Lucky", None).unwrap().lines[0].text, "d");
        assert!(pick_best(loose, "Eve", "Nothing", None).is_none());
    }

    #[test]
    fn a_line_with_endless_times_is_not_repeated_without_end() {
        let text = format!("{}la", "[00:01.00]".repeat(10_000));
        let lines = parse_lrc(&text);
        assert_eq!(lines.len(), MAX_STAMPS);
        assert_eq!(lines[0].text, "la");
    }
}
