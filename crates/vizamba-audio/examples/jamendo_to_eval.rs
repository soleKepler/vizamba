//! Converts the JamendoLyrics data set (<https://github.com/f90/jamendolyrics>) into the JSON files `karaoke_eval` reads.
//!
//! ```text
//! cargo run -p vizamba-audio --example jamendo_to_eval -- [jamendo folder] [output folder]
//! ```
//!
//! The defaults are `eval-data/jamendo` and `eval-data/jamendo-lyrics`. (It replaces `scripts/jamendo_to_eval.py`.)

use std::collections::HashMap;
use std::path::Path;

use serde_json::json;

/// A CSV file (with quotes, doubled quotes and line breaks inside quotes) as a list of records.
fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rows: Vec<Vec<String>> = Vec::new();
    let (mut row, mut field) = (Vec::new(), String::new());
    let (mut quoted, mut any) = (false, false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            ('"', true) => quoted = false,
            ('"', false) => {
                quoted = true;
                any = true;
            }
            (',', false) => {
                row.push(std::mem::take(&mut field));
                any = true;
            }
            ('\r', false) => {}
            ('\n', false) => {
                if any || !field.is_empty() {
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                }
                any = false;
            }
            (c, _) => {
                field.push(c);
                any = true;
            }
        }
    }
    if any || !field.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// A CSV file as records keyed by the names in its first row.
fn read_records(path: &Path) -> Vec<Record> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("could not read {}: {e}", path.display()));
    let mut rows = parse_csv(&text).into_iter();
    let Some(header) = rows.next() else { return Vec::new() };
    rows.map(|r| header.iter().cloned().zip(r).collect()).collect()
}

/// One row of a CSV file, by column name.
type Record = HashMap<String, String>;

fn is_nan(x: Option<&String>) -> bool {
    x.is_none_or(|x| x.is_empty() || x.eq_ignore_ascii_case("nan"))
}

fn stem(name: &str) -> &str {
    Path::new(name).file_stem().and_then(|s| s.to_str()).unwrap_or(name)
}

fn seconds_to_ms(x: Option<&String>) -> f64 {
    x.and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(0.0) * 1000.0
}

fn main() {
    let mut args = std::env::args().skip(1);
    let root = args.next().unwrap_or_else(|| "eval-data/jamendo".to_string());
    let out = args.next().unwrap_or_else(|| "eval-data/jamendo-lyrics".to_string());
    let (root, out) = (Path::new(&root), Path::new(&out));
    std::fs::create_dir_all(out).expect("create the output folder");

    let meta: HashMap<String, HashMap<String, String>> =
        read_records(&root.join("JamendoLyrics.csv")).into_iter().map(|r| (stem(r.get("Filepath").map_or("", String::as_str)).to_string(), r)).collect();

    let mut names: Vec<String> = std::fs::read_dir(root.join("annotations/words")).expect("read annotations/words").filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    let (mut done, mut bad) = (0, 0);
    for name in names {
        let song = stem(&name).to_string();
        let words = read_records(&root.join("annotations/words").join(&name));
        let lines = read_records(&root.join("annotations/lines").join(&name));
        // The words of each line: a line ends at the word that marks its end.
        let (mut groups, mut cur): (Vec<Vec<&Record>>, Vec<&Record>) = (Vec::new(), Vec::new());
        for w in &words {
            cur.push(w);
            if !is_nan(w.get("line_end")) {
                groups.push(std::mem::take(&mut cur));
            }
        }
        if !cur.is_empty() {
            groups.push(cur);
        }
        if groups.len() != lines.len() {
            bad += 1;
            println!("line count mismatch {song} {} {}", groups.len(), lines.len());
            continue;
        }
        let mut out_lines = Vec::new();
        let mut ok = true;
        for (g, l) in groups.iter().zip(&lines) {
            let text = l.get("lyrics_line").map_or("", |t| t.trim());
            // Where each word starts in the line, counted in characters.
            let mut offsets = Vec::new();
            let mut pos = 0;
            for token in text.split_whitespace() {
                let at = pos + text[pos..].find(token).expect("a token is in its own line");
                offsets.push(text[..at].chars().count());
                pos = at + token.len();
            }
            if offsets.len() != g.len() {
                ok = false;
                break;
            }
            out_lines.push(json!({
                "start_ms": seconds_to_ms(g[0].get("word_start")),
                "end_ms": seconds_to_ms(g[g.len() - 1].get("word_end")),
                "text": text,
                "words": g.iter().zip(&offsets).map(|(w, at)| json!({
                    "at_ms": seconds_to_ms(w.get("word_start")),
                    "end_ms": seconds_to_ms(w.get("word_end")),
                    "at_char": at,
                })).collect::<Vec<_>>(),
            }));
        }
        if !ok {
            bad += 1;
            println!("word count mismatch {song}");
            continue;
        }
        let m = meta.get(&song);
        let field = |k: &str| m.and_then(|m| m.get(k)).map(|v| json!(v)).unwrap_or(serde_json::Value::Null);
        let doc = json!({
            "id": song,
            "synced": true,
            "meta": {"language": field("Language"), "genre": field("Genre"), "polyphonic": field("Polyphonic"), "overlap": field("LyricOverlap"), "nonlexical": field("NonLexical")},
            "lines": out_lines,
        });
        std::fs::write(out.join(format!("{song}.json")), serde_json::to_vec(&doc).expect("serialise")).expect("write the song");
        done += 1;
    }
    println!("{done} songs converted, {bad} skipped");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_handles_quotes_and_line_breaks_inside_a_field() {
        let rows = parse_csv("a,b,c\r\n1,\"x, \"\"y\"\"\",\n\"two\nlines\",,z\n");
        assert_eq!(rows, vec![vec!["a", "b", "c"], vec!["1", "x, \"y\"", ""], vec!["two\nlines", "", "z"]]);
    }

    #[test]
    fn nan_means_nothing_there() {
        assert!(is_nan(None) && is_nan(Some(&String::new())) && is_nan(Some(&"NaN".to_string())));
        assert!(!is_nan(Some(&"1".to_string())));
    }
}
