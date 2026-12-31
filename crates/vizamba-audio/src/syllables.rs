pub fn is_turkish(text: &str) -> bool {
    let letters = text.chars().filter(|c| c.is_alphabetic()).count().max(1);
    let special = text.chars().filter(|c| "ıİğĞşŞ".contains(*c)).count();
    special * 100 >= letters
}

fn is_wide(c: char) -> bool {
    matches!(c as u32, 0x1100..=0x11FF | 0x2E80..=0xA4CF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFF60)
}

fn has_vowels(c: char) -> bool {
    c.is_ascii() || matches!(c as u32, 0xC0..=0x24F | 0x370..=0x3FF | 0x400..=0x52F)
}

fn is_vowel(c: char) -> bool {
    let l = c.to_lowercase().next().unwrap_or(c);
    "aeiouyàáâãäåæèéêëìíîïòóôõöøùúûüýÿœāēīōūăĕĭŏŭıαεηιουωάέήίόύώаеёиоуыэюяіїє".contains(l)
}

pub fn syllable_starts(text: &str, turkish: bool) -> Vec<usize> {
    let chars: Vec<char> = text.chars().collect();
    let mut starts = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_whitespace() || !chars[i].is_alphanumeric() {
            i += 1;
            continue;
        }
        let word_start = i;
        let mut j = i;
        while j < chars.len() && !chars[j].is_whitespace() {
            j += 1;
        }
        word_syllables(&chars[word_start..j], word_start, turkish, &mut starts);
        i = j;
    }
    if starts.is_empty() && chars.iter().any(|c| c.is_alphanumeric()) {
        starts.push(chars.iter().position(|c| c.is_alphanumeric()).unwrap_or(0));
    }
    starts
}

fn word_syllables(word: &[char], base: usize, turkish: bool, out: &mut Vec<usize>) {
    let first = word.iter().position(|c| c.is_alphanumeric());
    let Some(first) = first else { return };
    let mut count = 0;
    let mut other = 0;
    let mut in_vowels = false;
    let mut last_vowel_end: Option<usize> = None;
    for (k, &c) in word.iter().enumerate() {
        if is_wide(c) && c.is_alphanumeric() {
            out.push(base + k);
            count += 1;
            in_vowels = false;
            continue;
        }
        if !c.is_alphanumeric() {
            in_vowels = false;
            continue;
        }
        if !has_vowels(c) && c.is_alphabetic() {
            if other % 2 == 0 {
                out.push(base + k);
                count += 1;
            }
            other += 1;
            continue;
        }
        if is_vowel(c) {
            if turkish || !in_vowels {
                let mut s = k;
                if k > first && !is_vowel(word[k - 1]) && last_vowel_end.is_some_and(|e| e < k) && !word[k - 1].is_whitespace() {
                    s = k - 1;
                } else if count == 0 {
                    s = first;
                }
                out.push(base + s.max(first));
                count += 1;
            }
            in_vowels = true;
            last_vowel_end = Some(k);
        } else {
            in_vowels = false;
        }
    }
    if count == 0 && word.iter().any(|c| c.is_alphanumeric()) {
        out.push(base + first);
    }
}

pub fn syllable_count(text: &str) -> usize {
    syllable_starts(text, is_turkish(text)).len().max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_counts_vowel_groups_and_starts_at_the_consonant_before_the_vowel() {
        assert_eq!(syllable_starts("hello world", false), vec![0, 3, 6]);
        assert_eq!(syllable_starts("rhythm", false), vec![0]);
        assert_eq!(syllable_starts("I", false), vec![0]);
        assert_eq!(syllable_starts("beautiful day", false), vec![0, 4, 6, 10]);
    }

    #[test]
    fn turkish_counts_every_vowel() {
        let t = "Güneşin doğuşu";
        assert!(!is_turkish("Schöne Grüße aus Köln, über Mädchen und Öl"));
        assert!(is_turkish(t));
        assert_eq!(syllable_starts(t, true).len(), 6);
        assert_eq!(syllable_starts("saat", true).len(), 2);
    }

    #[test]
    fn wide_scripts_count_per_character_and_empty_text_has_none() {
        assert_eq!(syllable_starts("さよなら", false), vec![0, 1, 2, 3]);
        assert_eq!(syllable_starts("さよなら、", false), vec![0, 1, 2, 3]);
        assert!(syllable_starts("...", false).is_empty());
        assert_eq!(syllable_count("..."), 1);
    }
}
