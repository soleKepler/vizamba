//! Searching text the way people expect, in any language and script.
//!
//! Both the text and the query are *folded* before they are compared: broken down to NFKD, full
//! Unicode case folding (so ß matches ss, a final sigma matches σ, the ligature ﬁ matches fi, İ
//! and ı match i), and the marks that only decorate a letter are dropped (the accents of café, the
//! Arabic harakat, the Hebrew niqqud). Marks that are part of how a script is written (the vowel
//! signs and viramas of the Indic scripts) stay. Every folded byte remembers which character of
//! the original it came from, so a match can be shown on the original text, accents and all.
//!
//! Words are told apart with the Unicode word rules (UAX #29); scripts that do not put spaces
//! between words (Chinese, Japanese, Thai) are found by plain substring, which is what the folded
//! text allows.

use std::ops::Range;

use caseless::default_case_fold_str;
use unicode_normalization::char::{canonical_combining_class, is_combining_mark};
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

/// Folded text, and for each byte of it the index (in characters) of the original character it came from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Folded {
    pub text: String,
    origin: Vec<u32>,
}

fn is_indic(c: char) -> bool {
    ('\u{0900}'..='\u{0DFF}').contains(&c)
}

/// The Japanese voicing marks change the letter (か and が are different), so they stay.
fn is_kana_mark(c: char) -> bool {
    matches!(c, '\u{3099}' | '\u{309A}')
}

/// Is this a mark that only decorates a letter (so it is dropped)?
fn decorates(c: char) -> bool {
    (is_combining_mark(c) && canonical_combining_class(c) != 0 && !is_indic(c) && !is_kana_mark(c)) || c == '\u{0640}' /* Arabic tatweel */
}

/// Letters that do not break down into a letter and a mark are written the way a keyboard without
/// them would (and the dotless i as i).
fn spelled_out(c: char) -> impl Iterator<Item = char> {
    let s: &'static str = match c {
        'ı' => "i",
        'œ' => "oe",
        'æ' => "ae",
        'ø' => "o",
        'ł' => "l",
        'đ' | 'ð' => "d",
        'þ' => "th",
        _ => "",
    };
    let own = (s.is_empty()).then_some(c);
    own.into_iter().chain(s.chars())
}

/// Fold `s`, keeping where each byte came from. Runs of white space become one space.
pub fn fold_mapped(s: &str) -> Folded {
    let mut out = Folded::default();
    let mut last_space = true; // no space at the very start
    for (i, original) in s.chars().enumerate() {
        for d in std::iter::once(original).nfkd() {
            if decorates(d) {
                continue;
            }
            let folded: String = default_case_fold_str(&d.to_string()).chars().flat_map(spelled_out).collect();
            for f in folded.chars() {
                if f.is_whitespace() {
                    if last_space {
                        continue;
                    }
                    last_space = true;
                    out.text.push(' ');
                    out.origin.push(i as u32);
                } else {
                    last_space = false;
                    let mut buf = [0u8; 4];
                    let n = f.encode_utf8(&mut buf).len();
                    out.text.push(f);
                    out.origin.extend(std::iter::repeat_n(i as u32, n));
                }
            }
        }
    }
    if out.text.ends_with(' ') {
        out.text.pop();
        out.origin.pop();
    }
    out
}

/// The folded text only. Plain ASCII (most of a library's names) skips the Unicode machinery: nothing in it changes
/// but case and runs of white space, so the result is the same as `fold_mapped`'s, several times faster.
pub fn fold(s: &str) -> String {
    if !s.is_ascii() {
        return fold_mapped(s).text;
    }
    let mut out = String::with_capacity(s.len());
    let mut last_space = true; // no space at the very start
    for &b in s.as_bytes() {
        if matches!(b, 9..=13 | 32) {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(b.to_ascii_lowercase() as char);
            last_space = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

impl Folded {
    /// Where `needle` (already folded) occurs, as ranges of characters of the original text.
    pub fn find_all(&self, needle: &str) -> Vec<Range<usize>> {
        let mut found = Vec::new();
        if needle.is_empty() {
            return found;
        }
        let mut from = 0;
        while let Some(at) = self.text[from..].find(needle) {
            let start = from + at;
            let end = start + needle.len();
            let first = self.origin[start] as usize;
            let last = self.origin[end - 1] as usize;
            found.push(first..last + 1);
            // Overlapping matches are not interesting: go on after this one.
            from = end;
        }
        found
    }
}

/// A search typed by the user, folded and cut into its words.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Query {
    /// The whole search, folded, with single spaces.
    pub phrase: String,
    /// The words of it (UAX #29), folded; a script without spaces gives one word per character cluster.
    pub words: Vec<String>,
}

impl Query {
    pub fn new(typed: &str) -> Query {
        let phrase = fold(typed);
        let words = phrase.unicode_words().map(str::to_string).collect();
        Query { phrase, words }
    }

    pub fn is_empty(&self) -> bool {
        self.phrase.is_empty()
    }
}

/// How well a text matches, best first: the whole phrase in a row (and as whole words, and more
/// than once), then all the words somewhere in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Score(pub u32);

/// Score folded text against a query; `None` when it does not match.
pub fn score(folded: &str, q: &Query) -> Option<Score> {
    if q.is_empty() {
        return None;
    }
    if let Some(first) = folded.find(&q.phrase) {
        let boundary = |i: usize| {
            let before = folded[..i].chars().next_back();
            let after = folded[i + q.phrase.len()..].chars().next();
            before.is_none_or(|c| !c.is_alphanumeric()) && after.is_none_or(|c| !c.is_alphanumeric())
        };
        let mut s = 10_000;
        if boundary(first) {
            s += 1_000; // the phrase as whole words
        }
        s += (folded.matches(q.phrase.as_str()).count().min(9) as u32) * 10;
        s += 500u32.saturating_sub(first as u32 / 8).min(500) / 10; // earlier is slightly better
        return Some(Score(s));
    }
    if q.words.len() > 1 && q.words.iter().all(|w| folded.contains(w.as_str())) {
        return Some(Score(5_000 + q.words.len() as u32));
    }
    None
}

/// How many times the search is found in a text: the whole phrase (not overlapping), or, when only the
/// words are there, the fewest times any one of them is.
pub fn count_matches(folded: &str, q: &Query) -> usize {
    if q.is_empty() {
        return 0;
    }
    let phrase = folded.matches(q.phrase.as_str()).count();
    if phrase > 0 {
        return phrase;
    }
    q.words.iter().map(|w| folded.matches(w.as_str()).count()).min().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ascii_shortcut_folds_exactly_like_the_full_folding() {
        // Every ASCII character, alone and between letters and white space, plus names as a library holds them.
        let mut samples: Vec<String> = (0u8..128).map(|b| format!(" a{}B  {} c ", b as char, b as char)).collect();
        samples.extend(["", " ", "  \t\n x \u{b}\u{c} y", "AC/DC", "Guns N' Roses - Live (1991)", "ALL CAPS 123", "tab\tsep", "trailing   "].map(String::from));
        for text in &samples {
            assert!(text.is_ascii());
            assert_eq!(fold(text), fold_mapped(text).text, "{text:?}");
        }
        // Not ASCII: the full folding still runs.
        assert_eq!(fold("Straße ﬁn"), "strasse fin");
    }

    fn hits(text: &str, typed: &str) -> Vec<String> {
        let f = fold_mapped(text);
        let q = Query::new(typed);
        let chars: Vec<char> = text.chars().collect();
        let mut ranges = f.find_all(&q.phrase);
        if ranges.is_empty() {
            for w in &q.words {
                ranges.extend(f.find_all(w));
            }
        }
        ranges.into_iter().map(|r| chars[r].iter().collect()).collect()
    }

    fn matches(text: &str, typed: &str) -> bool {
        score(&fold(text), &Query::new(typed)).is_some()
    }

    #[test]
    fn case_and_the_dotted_and_dotless_i_fold_together() {
        assert!(matches("İstanbul ışık", "ISTANBUL"));
        assert!(matches("Işık", "isik"));
        assert!(matches("ısı", "ISI"));
        assert!(matches("DIYARBAKIR", "diyarbakır"));
        assert!(matches("Çalışma", "calisma"));
    }

    #[test]
    fn german_french_and_spanish_accents_and_the_sharp_s() {
        assert!(matches("Die Straße ist weiß", "STRASSE"));
        assert!(matches("strasse", "Straße"));
        assert!(matches("Un café très chaud", "cafe tres chaud"));
        assert!(matches("Œuvre ﬁne", "oeuvre fine"));
        assert!(matches("el señor y la niña", "senor nina"));
        assert!(matches("über Schönheit", "uber schonheit"));
    }

    #[test]
    fn greek_final_sigma_and_accents() {
        assert!(matches("ΟΔΥΣΣΕΥΣ", "οδυσσευς"));
        assert!(matches("οδυσσευσ", "ΟΔΥΣΣΕΥΣ"));
        assert!(matches("Ο Κόσμος", "κοσμος"));
    }

    #[test]
    fn cyrillic_case() {
        assert!(matches("Я помню чудное мгновенье", "ЧУДНОЕ МГНОВЕНЬЕ"));
        assert!(matches("ЁЖИК", "ёжик"));
    }

    #[test]
    fn arabic_vowel_marks_and_tatweel_are_ignored() {
        assert!(matches("مَرْحَبًا بِالْعَالَمِ", "مرحبا بالعالم"));
        assert!(matches("مرحبا", "مَرْحَبًا"));
        assert!(matches("كتـــاب", "كتاب"));
    }

    #[test]
    fn hebrew_points_are_ignored() {
        assert!(matches("שָׁלוֹם עוֹלָם", "שלום עולם"));
        assert!(matches("שלום", "שָׁלוֹם"));
    }

    #[test]
    fn chinese_japanese_and_thai_are_found_in_the_middle_of_a_line() {
        assert!(matches("我爱你中国的山山水水", "中国"));
        assert!(matches("夜空に輝く星を見上げて", "輝く"));
        assert!(matches("ผมรักเธอมากที่สุดในโลก", "รักเธอ"));
        // Half-width katakana and full-width forms fold together.
        assert!(matches("ｶﾀｶﾅ ＡＢＣ", "カタカナ abc"));
    }

    #[test]
    fn the_japanese_voicing_marks_are_part_of_the_letter() {
        assert!(!matches("はか", "ばか"));
        assert!(matches("ばか者", "ばか"));
        assert!(!matches("かな", "がな"));
    }

    #[test]
    fn korean_and_hindi_keep_what_makes_the_letters() {
        assert!(matches("사랑해요 나의 모든 것", "나의 모든"));
        assert!(matches("मैं तुमसे प्यार करता हूँ", "प्यार करता"));
        // A vowel sign is part of the letter: कि is not क.
        assert!(!matches("कि", "कु"));
    }

    #[test]
    fn a_phrase_across_a_line_break_matches() {
        assert!(matches("hello darling\nit is you", "darling it"));
        assert!(matches("hello darling\n\n  it is you", "darling   IT is"));
        assert!(matches("ليلٌ طويل\nوأنا وحدي", "طويل وانا"));
    }

    #[test]
    fn mixed_scripts_in_one_line() {
        assert!(matches("Tokyo 東京 is big", "東京 IS"));
        assert!(matches("café Привет", "cafe привет"));
    }

    #[test]
    fn the_highlight_covers_the_original_characters_with_their_accents() {
        assert_eq!(hits("Un café très chaud", "cafe"), ["café"]);
        assert_eq!(hits("Die STRASSE ist lang", "straße"), ["STRASSE"]);
        assert_eq!(hits("Işık ve ısı", "isik"), ["Işık"]);
        assert_eq!(hits("مَرْحَبًا بالعالم", "مرحبا"), ["مَرْحَبًا"]);
        assert_eq!(hits("שָׁלוֹם עולם", "שלום"), ["שָׁלוֹם"]);
        assert_eq!(hits("夜空に輝く星", "輝く"), ["輝く"]);
        assert_eq!(hits("a ﬁne day", "fine"), ["ﬁne"]);
    }

    #[test]
    fn a_hit_across_a_line_break_is_highlighted_on_both_lines() {
        let text = "hello darling\nit is you";
        let f = fold_mapped(text);
        let r = f.find_all(&Query::new("darling it").phrase);
        let chars: Vec<char> = text.chars().collect();
        assert_eq!(chars[r[0].clone()].iter().collect::<String>(), "darling\nit");
    }

    #[test]
    fn the_whole_phrase_in_a_row_ranks_above_the_words_scattered() {
        let q = Query::new("love me");
        let exact = score(&fold("oh love me tender"), &q).unwrap();
        let scattered = score(&fold("love is here, so hold me"), &q).unwrap();
        assert!(exact > scattered);
        // As whole words beats inside a word.
        let word = score(&fold("you love me"), &q).unwrap();
        let inside = score(&fold("glove men"), &q).unwrap();
        assert!(word > inside);
        // More than once is better.
        assert!(score(&fold("love me, love me"), &q).unwrap() > score(&fold("love me"), &q).unwrap());
        assert!(score(&fold("nothing alike"), &q).is_none());
    }

    #[test]
    fn matches_are_counted_by_phrase_or_by_the_fewest_word() {
        let q = Query::new("kaç");
        assert_eq!(count_matches(&fold("Kaç kere, kaç kere, KAÇ"), &q), 3);
        assert_eq!(count_matches(&fold("hiç yok"), &q), 0);
        let q = Query::new("love me");
        assert_eq!(count_matches(&fold("love me, love me tender"), &q), 2);
        assert_eq!(count_matches(&fold("love is love, hold me"), &q), 1); // only the words, apart: the fewest
    }

    #[test]
    fn words_are_cut_with_the_unicode_rules() {
        assert_eq!(Query::new("Don't  stop, Café!").words, ["don't", "stop", "cafe"]);
        assert!(!Query::new("   ").phrase.contains(' ') && Query::new("   ").is_empty());
    }
}
