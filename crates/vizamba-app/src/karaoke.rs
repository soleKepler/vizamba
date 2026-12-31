use crate::ui::theme::lyrics as ly;

pub fn estimate_ms(text: &str) -> i64 {
    let mut syllables = 0i64;
    let mut wide = 0i64;
    let mut other = 0i64;
    for word in text.split_whitespace() {
        let mut in_vowels = false;
        let mut found = false;
        let mut letters = false;
        for c in word.chars() {
            if is_wide(c) && c.is_alphanumeric() {
                wide += 1;
                in_vowels = false;
                continue;
            }
            if !c.is_alphanumeric() {
                in_vowels = false;
                continue;
            }
            letters = true;
            if !has_vowels(c) {
                if !is_consonant_script(c) {
                    in_vowels = false;
                    continue;
                }
                other += 1;
                in_vowels = false;
                found = true;
                continue;
            }
            let vowel = is_vowel(c);
            if vowel && !in_vowels {
                syllables += 1;
                found = true;
            }
            in_vowels = vowel;
        }
        if letters && !found {
            syllables += 1;
        }
    }
    (syllables * ly::SYLLABLE_MS + wide * ly::WIDE_CHAR_MS + other * ly::SYLLABLE_MS / 2).max(ly::SYLLABLE_MS)
}

fn has_vowels(c: char) -> bool {
    c.is_ascii() || matches!(c as u32, 0xC0..=0x24F | 0x370..=0x3FF | 0x400..=0x52F)
}

fn is_consonant_script(c: char) -> bool {
    !has_vowels(c) && c.is_alphabetic()
}

fn is_vowel(c: char) -> bool {
    let l = c.to_lowercase().next().unwrap_or(c);
    "aeiouyàáâãäåæèéêëìíîïòóôõöøùúûüýÿœāēīōūăĕĭŏŭαεηιουωάέήίόύώаеёиоуыэюяіїє".contains(l)
}

fn is_wide(c: char) -> bool {
    matches!(c as u32, 0x1100..=0x11FF | 0x2E80..=0xA4CF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFF60)
}

pub fn window_end(start: i64, next_start: Option<i64>, text: &str) -> i64 {
    match next_start.filter(|e| *e > start) {
        Some(e) => e,
        None => start + (estimate_ms(text) * 2).max(ly::LAST_LINE_MS),
    }
}

pub fn estimated_progress(start: i64, end: i64, now_ms: i64, text: &str) -> f32 {
    let window = (end - start).max(1);
    let mut sing = estimate_ms(text);
    if window <= ly::CLOSE_LINE_MS {
        sing = sing.max(window * ly::CLOSE_LINE_SHARE / 100);
    }
    let sing = sing.min(window);
    ((now_ms - start) as f32 / sing as f32).clamp(0.0, 1.0)
}

pub fn vocal_progress(start: i64, end: i64, now_ms: i64, text: &str, spans: &[(u32, u32)]) -> Option<f32> {
    let n = text.chars().count() as i64;
    let mut active = 0i64;
    let mut elapsed = 0i64;
    for &(a, b) in spans {
        let (a, b) = ((a as i64).max(start), (b as i64).min(end));
        if b <= a {
            continue;
        }
        active += b - a;
        if now_ms > a {
            elapsed += now_ms.min(b) - a;
        }
    }
    if active < ly::MIN_VOCAL_MS || active < n * ly::MIN_VOCAL_MS_PER_CHAR {
        return None;
    }
    let sing = active.min(n * ly::SWEEP_MS_PER_CHAR_MAX).max(1);
    Some((elapsed as f32 / sing as f32).clamp(0.0, 1.0))
}

pub fn aligned_progress(out: &vizamba_audio::align::LineOut, text: &str, now_ms: i64) -> f32 {
    let n = text.chars().count().max(1) as f64;
    let now = now_ms as f64;
    let Some(first) = out.syllables.first() else { return 0.0 };
    if now <= first.0 {
        return 0.0;
    }
    let end = out.span.1.max(out.syllables.last().map_or(0.0, |s| s.0 + 1.0));
    if now >= end {
        return 1.0;
    }
    let k = out.syllables.iter().rposition(|s| s.0 <= now).unwrap_or(0);
    let (t0, c0) = out.syllables[k];
    let (t1, c1) = out.syllables.get(k + 1).map_or((end, n as usize), |s| *s);
    let across = ((now - t0) / (t1 - t0).max(1.0)).clamp(0.0, 1.0);
    ((c0 as f64 + (c1 as f64 - c0 as f64) * across) / n).clamp(0.0, 1.0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_aligned_line_reaches_each_syllable_at_its_time_and_holds_when_done() {
        let out = vizamba_audio::align::LineOut { span: (1000.0, 3000.0), syllables: vec![(1000.0, 0), (1500.0, 6), (2200.0, 12)], confidence: 0.9, weak: false };
        let text = "hello world again";
        let p = |t| aligned_progress(&out, text, t);
        assert_eq!(p(900), 0.0);
        assert!((p(1500) - 6.0 / 17.0).abs() < 1e-4);
        assert!((p(1250) - 3.0 / 17.0).abs() < 1e-4);
        assert!(p(2600) > 12.0 / 17.0 && p(2600) < 1.0);
        assert_eq!(p(3000), 1.0);
        assert_eq!(p(60_000), 1.0);
    }

    #[test]
    fn syllables_are_counted_by_vowel_groups_and_wide_characters_by_themselves() {
        assert_eq!(estimate_ms("hello world"), 3 * ly::SYLLABLE_MS);
        assert_eq!(estimate_ms("I"), ly::SYLLABLE_MS);
        assert_eq!(estimate_ms("rhythm"), ly::SYLLABLE_MS);
        assert_eq!(estimate_ms("さよなら"), 4 * ly::WIDE_CHAR_MS);
        assert_eq!(estimate_ms(""), ly::SYLLABLE_MS);
    }

    #[test]
    fn other_scripts_are_not_counted_as_one_syllable_per_word() {
        assert_eq!(estimate_ms("привет мир"), 3 * ly::SYLLABLE_MS);
        assert_eq!(estimate_ms("שלום עולם"), 4 * ly::SYLLABLE_MS);
        assert!(estimate_ms("Où êtes-vous") >= 3 * ly::SYLLABLE_MS);
    }

    #[test]
    fn a_line_that_is_followed_closely_is_not_swept_faster_than_most_of_its_window() {
        let p = estimated_progress(0, 5000, 2200, "hello world");
        assert!(p < 0.7, "{p}");
        assert_eq!(estimated_progress(0, 5000, 3500, "hello world"), 1.0);
        let long_gap = estimated_progress(0, 60_000, 660, "hello world");
        assert_eq!(long_gap, 1.0);
    }

    #[test]
    fn the_last_line_has_a_window_of_its_own() {
        assert_eq!(window_end(1000, Some(5000), "x"), 5000);
        assert_eq!(window_end(1000, None, "x"), 1000 + ly::LAST_LINE_MS);
        assert_eq!(window_end(1000, Some(1000), "x"), 1000 + ly::LAST_LINE_MS);
    }

    #[test]
    fn the_highlight_follows_the_singing_and_waits_through_the_instrumental() {
        let spans = [(10_000, 12_000), (14_000, 16_000)];
        let text = "0123456789ab";
        let p = |now| vocal_progress(10_000, 30_000, now, text, &spans).unwrap();
        assert_eq!(p(9_000), 0.0);
        assert!((p(11_000) - 1.0 / 3.0).abs() < 1e-4);
        assert!((p(12_000) - 2.0 / 3.0).abs() < 1e-4);
        assert!((p(13_500) - 2.0 / 3.0).abs() < 1e-4, "held in the gap between two sung parts");
        assert!((p(16_000) - 1.0).abs() < 1e-4);
        assert_eq!(p(29_000), 1.0, "held through the instrumental, not crawling");
    }

    #[test]
    fn vocals_outside_the_window_do_not_count_and_too_little_falls_back() {
        let spans = [(1_000, 5_000), (20_000, 25_000)];
        assert_eq!(vocal_progress(10_000, 18_000, 12_000, "la la la", &spans), None);
        assert_eq!(vocal_progress(10_000, 18_000, 12_000, "la", &[(10_000, 10_200)]), None);
        assert_eq!(vocal_progress(10_000, 18_000, 12_000, "a long long long long line of words", &[(10_000, 10_900)]), None);
    }

    #[test]
    fn a_crawl_is_prevented_when_the_vocal_spans_are_much_longer_than_the_line() {
        let long = [(0, 20_000)];
        let p = vocal_progress(0, 20_000, 2_500, "0123456789", &long).unwrap();
        assert_eq!(p, 1.0);
    }

    #[test]
    fn without_vocals_the_line_is_estimated_from_its_syllables() {
        let p = |now| estimated_progress(1000, 31_000, now, "hello world");
        assert_eq!(p(1000), 0.0);
        assert!((p(1000 + 3 * ly::SYLLABLE_MS / 2) - 0.5).abs() < 1e-4);
        assert_eq!(p(1000 + 3 * ly::SYLLABLE_MS), 1.0);
        assert_eq!(estimated_progress(1000, 1400, 1400, "hello world"), 1.0, "never longer than the window");
    }
}
