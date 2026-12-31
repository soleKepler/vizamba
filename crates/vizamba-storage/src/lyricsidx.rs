//! The lyrics index: the lyrics of the library's songs kept on this computer, so that searching
//! them is instant and never asks the server. The text is stored as the server gave it; the folded
//! copy used for matching (see `textmatch`) is made when the index is loaded and lives in memory.

use std::sync::Arc;

use redb::{Database, Durability, ReadableDatabase, ReadableTable};
use serde::{Deserialize, Serialize};

use crate::db::{Storage, LYRICS_INDEX};
use crate::error::Result;
use crate::stored::{decode, encode};
use crate::textmatch::{self, Query, Score};

/// The lyrics of one song as the index keeps them. No lines means the server has none.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct IndexedLyrics {
    pub synced: bool,
    /// Start time (ms, or -1 without one) and text of each line.
    pub lines: Vec<(i64, String)>,
    /// When it was asked for (ms since the epoch): a song without lyrics is asked again after a week.
    pub fetched_ms: u64,
}

#[derive(Serialize, Deserialize)]
struct LyricsV1 {
    synced: bool,
    lines: Vec<(i64, String)>,
    fetched_ms: u64,
}

#[derive(Serialize, Deserialize)]
enum StoredLyrics {
    V1(LyricsV1),
}

pub struct LyricsIndexRepo {
    db: Arc<Database>,
}

impl Storage {
    pub fn lyrics_index(&self) -> LyricsIndexRepo {
        LyricsIndexRepo { db: self.db.clone() }
    }
}

impl LyricsIndexRepo {
    pub fn put(&self, song_id: &str, lyrics: &IndexedLyrics) -> Result<()> {
        let value = encode(&StoredLyrics::V1(LyricsV1 { synced: lyrics.synced, lines: lyrics.lines.clone(), fetched_ms: lyrics.fetched_ms }))?;
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::None)?; // a lost write is only asked for again
        {
            let mut table = write.open_table(LYRICS_INDEX)?;
            table.insert(song_id, value.as_slice())?;
        }
        write.commit()?;
        Ok(())
    }

    pub fn get(&self, song_id: &str) -> Result<Option<IndexedLyrics>> {
        let read = self.db.begin_read()?;
        let table = read.open_table(LYRICS_INDEX)?;
        Ok(match table.get(song_id)? {
            Some(v) => {
                let StoredLyrics::V1(l) = decode(v.value())?;
                Some(IndexedLyrics { synced: l.synced, lines: l.lines, fetched_ms: l.fetched_ms })
            }
            None => None,
        })
    }

    /// Every song the index knows about: its id, when it was asked for, and whether it has lyrics.
    pub fn known(&self) -> Result<Vec<(String, u64, bool)>> {
        let read = self.db.begin_read()?;
        let table = read.open_table(LYRICS_INDEX)?;
        let mut out = Vec::new();
        for row in table.iter()? {
            let (k, v) = row?;
            let StoredLyrics::V1(l) = decode(v.value())?;
            out.push((k.value().to_string(), l.fetched_ms, !l.lines.is_empty()));
        }
        Ok(out)
    }

    /// Fold everything that has lyrics, for searching.
    pub fn load(&self) -> Result<LyricsIndex> {
        let read = self.db.begin_read()?;
        let table = read.open_table(LYRICS_INDEX)?;
        let mut index = LyricsIndex::default();
        for row in table.iter()? {
            let (k, v) = row?;
            let StoredLyrics::V1(l) = decode(v.value())?;
            if !l.lines.is_empty() {
                index.add(k.value(), l.lines.iter().map(|(_, t)| t.as_str()));
            }
        }
        Ok(index)
    }
}

/// One song's lyrics folded for searching.
#[derive(Debug, Clone, PartialEq)]
struct Doc {
    id: String,
    folded: String,
    /// Where each line starts in `folded` (an empty line starts where the next one does).
    line_starts: Vec<u32>,
}

/// All the folded lyrics. Held in memory: about as large as the lyrics themselves.
#[derive(Debug, Clone, Default)]
pub struct LyricsIndex {
    docs: Vec<Doc>,
    pos: std::collections::HashMap<String, usize>,
}

/// A song whose lyrics match a search, best first.
#[derive(Debug, Clone, PartialEq)]
pub struct LyricsHit {
    pub song_id: String,
    pub score: Score,
    /// The line the first match is on.
    pub line: usize,
    /// How many times the search is found in the song's lyrics.
    pub matches: usize,
}

impl LyricsIndex {
    /// Add (or replace) a song's lyrics.
    pub fn add<'a>(&mut self, song_id: &str, lines: impl Iterator<Item = &'a str>) {
        let mut folded = String::new();
        let mut line_starts = Vec::new();
        for line in lines {
            let f = textmatch::fold(line);
            line_starts.push(folded.len() as u32 + if folded.is_empty() || f.is_empty() { 0 } else { 1 });
            if !f.is_empty() {
                if !folded.is_empty() {
                    folded.push(' ');
                }
                folded.push_str(&f);
            }
        }
        let doc = Doc { id: song_id.to_string(), folded, line_starts };
        match self.pos.get(&doc.id) {
            Some(&i) => self.docs[i] = doc,
            None => {
                self.pos.insert(doc.id.clone(), self.docs.len());
                self.docs.push(doc);
            }
        }
    }

    pub fn len(&self) -> usize {
        self.docs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    pub fn contains(&self, song_id: &str) -> bool {
        self.pos.contains_key(song_id)
    }

    /// The songs whose lyrics match, best first (an exact phrase before the words found apart).
    pub fn search(&self, q: &Query, limit: usize) -> Vec<LyricsHit> {
        let mut hits: Vec<LyricsHit> = self
            .docs
            .iter()
            .filter_map(|d| {
                let score = textmatch::score(&d.folded, q)?;
                let at = d.folded.find(&q.phrase).or_else(|| q.words.iter().filter_map(|w| d.folded.find(w.as_str())).min()).unwrap_or(0);
                let line = d.line_starts.partition_point(|&s| s as usize <= at).saturating_sub(1);
                Some(LyricsHit { song_id: d.id.clone(), score, line, matches: textmatch::count_matches(&d.folded, q) })
            })
            .collect();
        hits.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.song_id.cmp(&b.song_id)));
        hits.truncate(limit);
        hits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lyrics(lines: &[&str]) -> IndexedLyrics {
        IndexedLyrics { synced: true, lines: lines.iter().enumerate().map(|(i, t)| (i as i64 * 1000, t.to_string())).collect(), fetched_ms: 1 }
    }

    #[test]
    fn lyrics_are_stored_loaded_and_searched_in_many_languages() {
        let s = Storage::in_memory().unwrap();
        let repo = s.lyrics_index();
        repo.put("tr", &lyrics(&["Işık yok mu", "Karanlıkta kaldım"])).unwrap();
        repo.put("de", &lyrics(&["Die Straße ist lang", "und ich geh allein"])).unwrap();
        repo.put("ar", &lyrics(&["مَرْحَبًا يا حبيبي", "ليلٌ طويل"])).unwrap();
        repo.put("zh", &lyrics(&["我爱你中国", "山山水水"])).unwrap();
        repo.put("th", &lyrics(&["ผมรักเธอมากที่สุด"])).unwrap();
        repo.put("none", &IndexedLyrics { synced: false, lines: vec![], fetched_ms: 5 }).unwrap();
        let index = repo.load().unwrap();
        assert_eq!(index.len(), 5);
        let find = |q: &str| index.search(&Query::new(q), 10).into_iter().map(|h| (h.song_id, h.line)).collect::<Vec<_>>();
        assert_eq!(find("ISIK"), [("tr".to_string(), 0)]);
        assert_eq!(find("karanlikta"), [("tr".to_string(), 1)]);
        assert_eq!(find("strasse ist"), [("de".to_string(), 0)]);
        assert_eq!(find("مرحبا"), [("ar".to_string(), 0)]);
        assert_eq!(find("طويل"), [("ar".to_string(), 1)]);
        assert_eq!(find("中国"), [("zh".to_string(), 0)]);
        assert_eq!(find("รักเธอ"), [("th".to_string(), 0)]);
        // A phrase across a line break.
        assert_eq!(find("lang und ich"), [("de".to_string(), 0)]);
        assert!(find("not in any song").is_empty());
        // What the server has none of is known, so it is not asked again at once.
        let known = repo.known().unwrap();
        assert!(known.iter().any(|(id, ms, has)| id == "none" && *ms == 5 && !*has));
        assert_eq!(repo.get("de").unwrap().unwrap().lines.len(), 2);
    }

    #[test]
    fn a_hit_says_how_many_times_the_search_is_in_the_song() {
        let mut index = LyricsIndex::default();
        index.add("many", ["Kaç kere", "kaç yıl", "ya da kaç gün"].into_iter());
        index.add("one", ["bir kaç"].into_iter());
        let hits = index.search(&Query::new("kac"), 5);
        let by = |id: &str| hits.iter().find(|h| h.song_id == id).map(|h| h.matches);
        assert_eq!((by("many"), by("one")), (Some(3), Some(1)));
        // The more matches, the higher it ranks among equals.
    }

    #[test]
    fn the_whole_phrase_ranks_first() {
        let mut index = LyricsIndex::default();
        index.add("apart", ["love is a word", "tell me more"].into_iter());
        index.add("exact", ["oh love me tender"].into_iter());
        let hits = index.search(&Query::new("love me"), 5);
        assert_eq!(hits[0].song_id, "exact");
        assert_eq!(hits[1].song_id, "apart");
    }
}
