use vizamba_storage::model::ArtistRef;

#[derive(Debug, Clone, PartialEq)]
pub struct Credit {
    pub id: Option<String>,
    pub name: String,
}

const SEPARATORS: [&str; 14] = [", ", " & ", " and ", " feat. ", " feat ", " ft. ", " ft ", " featuring ", " with ", " x ", " × ", " / ", "; ", " + "];

pub fn simple(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

pub fn split_names(display: &str) -> Vec<String> {
    let mut text = display.trim().to_string();
    for open in [" (feat. ", " (ft. ", " (featuring ", " [feat. ", " [ft. "] {
        if let Some(at) = text.to_ascii_lowercase().find(open) {
            text = format!("{} feat. {}", &text[..at], text[at + open.len()..].trim_end_matches([')', ']']));
        }
    }
    // ASCII only: the separators are ASCII, and lower-casing must not change any byte offset.
    let lower = text.to_ascii_lowercase();
    let mut cuts: Vec<(usize, usize)> = Vec::new();
    for sep in SEPARATORS {
        let mut from = 0;
        while let Some(at) = lower[from..].find(sep) {
            let start = from + at;
            cuts.push((start, start + sep.len()));
            from = start + sep.len();
        }
    }
    cuts.sort();
    let mut names = Vec::new();
    let mut last = 0;
    for (start, end) in cuts {
        if start < last {
            continue;
        }
        names.push(text[last..start].trim().to_string());
        last = end;
    }
    names.push(text[last..].trim().to_string());
    names.retain(|n| n.chars().any(|c| c.is_alphanumeric()));
    names
}

pub fn credits(display: Option<&str>, primary_id: Option<&str>, listed: &[ArtistRef], name_of: &dyn Fn(&str) -> Option<String>, id_of: &dyn Fn(&str) -> Option<String>) -> Vec<Credit> {
    let resolve = |id: Option<String>, name: String| {
        let id = id.filter(|i| !i.is_empty()).or_else(|| id_of(&name));
        Credit { id, name }
    };
    let from_list: Vec<Credit> = listed.iter().filter(|a| !a.name.trim().is_empty()).map(|a| resolve(a.id.clone(), a.name.trim().to_string())).collect();
    if !from_list.is_empty() {
        return from_list;
    }
    let Some(display) = display.map(str::trim).filter(|d| !d.is_empty()) else { return Vec::new() };
    let primary_name = primary_id.and_then(name_of);
    if let (Some(id), Some(name)) = (primary_id, &primary_name) {
        if simple(name) == simple(display) {
            return vec![Credit { id: Some(id.to_string()), name: display.to_string() }];
        }
    }
    let pieces = split_names(display);
    if pieces.len() <= 1 {
        return vec![resolve(primary_id.map(str::to_string), display.to_string())];
    }
    if let (Some(_), Some(name)) = (primary_id, &primary_name) {
        if !pieces.iter().any(|p| simple(p) == simple(name)) {
            return vec![Credit { id: primary_id.map(str::to_string), name: display.to_string() }];
        }
    }
    pieces
        .into_iter()
        .map(|piece| {
            let is_primary = primary_name.as_deref().is_some_and(|n| simple(n) == simple(&piece));
            resolve(if is_primary { primary_id.map(str::to_string) } else { None }, piece)
        })
        .collect()
}

pub fn join(credits: &[Credit]) -> String {
    credits.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup() -> (impl Fn(&str) -> Option<String>, impl Fn(&str) -> Option<String>) {
        let known = [("a", "Artist A"), ("t", "Tyler, The Creator"), ("s", "Simon and Garfunkel")];
        (
            move |id: &str| known.iter().find(|k| k.0 == id).map(|k| k.1.to_string()),
            move |name: &str| known.iter().find(|k| simple(k.1) == simple(name)).map(|k| k.0.to_string()),
        )
    }

    #[test]
    fn names_whose_lower_case_is_longer_do_not_shift_the_cuts() {
        assert_eq!(split_names("İİ feat. X"), vec!["İİ".to_string(), "X".to_string()]);
        assert_eq!(split_names("İbrahim Tatlıses & Ümit"), vec!["İbrahim Tatlıses".to_string(), "Ümit".to_string()]);
    }

    #[test]
    fn names_are_split_on_the_usual_separators_and_on_feat_in_brackets() {
        assert_eq!(split_names("A & B"), vec!["A", "B"]);
        assert_eq!(split_names("A, B and C"), vec!["A", "B", "C"]);
        assert_eq!(split_names("A (feat. B)"), vec!["A", "B"]);
        assert_eq!(split_names("A FEAT. B"), vec!["A", "B"]);
        assert_eq!(split_names("Solo"), vec!["Solo"]);
        assert_eq!(split_names(" , "), Vec::<String>::new());
    }

    #[test]
    fn the_servers_list_is_used_as_it_is_and_an_unknown_artist_gets_no_id() {
        let (name_of, id_of) = lookup();
        let listed = vec![ArtistRef { id: Some("a".into()), name: "Artist A".into() }, ArtistRef { id: None, name: "Artist B".into() }];
        let got = credits(Some("Artist A & Artist B"), Some("a"), &listed, &name_of, &id_of);
        assert_eq!(got, vec![Credit { id: Some("a".into()), name: "Artist A".into() }, Credit { id: None, name: "Artist B".into() }]);
        let by_name = vec![ArtistRef { id: None, name: "Artist A".into() }];
        assert_eq!(credits(None, None, &by_name, &name_of, &id_of)[0].id.as_deref(), Some("a"), "an unlisted id is found by name in the library");
    }

    #[test]
    fn without_a_list_the_display_text_is_split_only_when_that_is_safe() {
        let (name_of, id_of) = lookup();
        let got = credits(Some("Artist A & Artist B"), Some("a"), &[], &name_of, &id_of);
        assert_eq!(got, vec![Credit { id: Some("a".into()), name: "Artist A".into() }, Credit { id: None, name: "Artist B".into() }]);
        let whole = credits(Some("Tyler, The Creator"), Some("t"), &[], &name_of, &id_of);
        assert_eq!(whole, vec![Credit { id: Some("t".into()), name: "Tyler, The Creator".into() }], "a known name with a separator in it stays one artist");
        let duo = credits(Some("Simon and Garfunkel"), Some("s"), &[], &name_of, &id_of);
        assert_eq!(duo.len(), 1);
        let odd = credits(Some("X & Y"), Some("a"), &[], &name_of, &id_of);
        assert_eq!(odd, vec![Credit { id: Some("a".into()), name: "X & Y".into() }], "when the known artist cannot be found in the text, nothing is guessed");
        assert!(credits(Some("  "), None, &[], &name_of, &id_of).is_empty());
        assert!(credits(None, Some("a"), &[], &name_of, &id_of).is_empty());
    }

    #[test]
    fn a_split_name_that_matches_a_library_artist_links_to_it_and_the_text_is_rejoined() {
        let (name_of, id_of) = lookup();
        let got = credits(Some("Nobody & Artist A"), None, &[], &name_of, &id_of);
        assert_eq!(got[1].id.as_deref(), Some("a"));
        assert_eq!(got[0].id, None);
        assert_eq!(join(&got), "Nobody, Artist A");
    }
}
