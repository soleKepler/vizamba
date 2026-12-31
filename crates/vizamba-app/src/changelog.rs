pub const TEXT: &str = include_str!("../../../CHANGELOG.md");

/// The newest versions of the changelog written in the other languages (`changelog/xx.md`, the
/// same layout as `CHANGELOG.md`). A version a language does not have shows in English.
fn translated(language: crate::i18n::Language) -> Option<&'static str> {
    use crate::i18n::Language as L;
    Some(match language {
        L::Turkish => include_str!("changelog/tr.md"),
        L::German => include_str!("changelog/de.md"),
        L::Spanish => include_str!("changelog/es.md"),
        L::French => include_str!("changelog/fr.md"),
        L::Portuguese => include_str!("changelog/pt.md"),
        L::Russian => include_str!("changelog/ru.md"),
        L::Arabic => include_str!("changelog/ar.md"),
        L::Chinese => include_str!("changelog/zh.md"),
        L::Japanese => include_str!("changelog/ja.md"),
        L::Hindi => include_str!("changelog/hi.md"),
        L::English => return None,
    })
}

fn version_id(title: &str) -> &str {
    title.split(" · ").next().unwrap_or(title).trim()
}

/// The versions in the user's language: the English list, with each version replaced by its
/// translation where there is a complete one (the title stays the English one, which is the version).
pub fn localized(language: crate::i18n::Language) -> Vec<Version> {
    let english = versions(TEXT);
    let Some(text) = translated(language) else { return english };
    let other = versions(text);
    english
        .into_iter()
        .map(|v| match other.iter().find(|o| version_id(&o.title) == version_id(&v.title) && complete(o, &v)) {
            Some(o) => Version { title: v.title, groups: o.groups.clone() },
            None => v,
        })
        .collect()
}

/// Whether a translated version says everything the English one does (a partly translated one shows in English).
fn complete(translated: &Version, english: &Version) -> bool {
    translated.groups.len() == english.groups.len() && translated.groups.iter().zip(&english.groups).all(|(a, b)| a.items.len() == b.items.len())
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub name: String,
    pub items: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Version {
    pub title: String,
    pub groups: Vec<Group>,
}

pub fn groups(text: &str) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    for line in text.lines() {
        let line = line.trim_end();
        if let Some(name) = line.strip_prefix("### ") {
            out.push(Group { name: name.trim().to_string(), items: Vec::new() });
        } else if let Some(name) = line.strip_prefix("## ") {
            out.push(Group { name: name.trim().to_string(), items: Vec::new() });
        } else if let Some(item) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            if out.is_empty() {
                out.push(Group { name: String::new(), items: Vec::new() });
            }
            if let Some(g) = out.last_mut() {
                g.items.push(item.trim().to_string());
            }
        } else if !line.trim().is_empty() && !line.starts_with('#') {
            if let Some(last) = out.last_mut().and_then(|g| g.items.last_mut()) {
                last.push(' ');
                last.push_str(line.trim());
            }
        }
    }
    out
}

pub fn versions(text: &str) -> Vec<Version> {
    let mut out: Vec<Version> = Vec::new();
    let mut body = String::new();
    let mut title: Option<String> = None;
    let flush = |title: &mut Option<String>, body: &mut String, out: &mut Vec<Version>| {
        if let Some(t) = title.take() {
            out.push(Version { title: t, groups: groups(body) });
        }
        body.clear();
    };
    for line in text.lines() {
        if let Some(t) = line.strip_prefix("## ") {
            flush(&mut title, &mut body, &mut out);
            title = Some(t.trim().to_string());
        } else if title.is_some() {
            body.push_str(line);
            body.push('\n');
        }
    }
    flush(&mut title, &mut body, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_split_by_their_headings_and_grouped() {
        let v = versions("# Changelog\n\nintro\n\n## 1.0 · today\n\n### New\n- One thing\n  that wraps\n- Two\n\n### Fixed\n- Three\n\n## 0.9\n\n### New\n- Old\n");
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].title, "1.0 · today");
        assert_eq!(v[0].groups.len(), 2);
        assert_eq!(v[0].groups[0].items, ["One thing that wraps", "Two"]);
        assert_eq!(v[0].groups[1], Group { name: "Fixed".into(), items: vec!["Three".into()] });
        assert_eq!(v[1].groups[0].items, ["Old"]);
    }

    #[test]
    fn notes_written_with_star_bullets_and_a_second_level_heading_are_read_too() {
        let g = groups("## What's changed\n* One\n* Two\n");
        assert_eq!(g, vec![Group { name: "What's changed".into(), items: vec!["One".into(), "Two".into()] }]);
    }

    #[test]
    fn release_notes_without_a_version_heading_are_grouped_too() {
        let g = groups("### New\n- A\n### Improved\n- B\n- C\n");
        assert_eq!(g.iter().map(|g| (g.name.as_str(), g.items.len())).collect::<Vec<_>>(), [("New", 1), ("Improved", 2)]);
    }

    #[test]
    fn every_translated_changelog_has_the_same_groups_as_the_english_one() {
        use crate::i18n::Language as L;
        let english = versions(TEXT);
        for l in [L::Turkish, L::German, L::Spanish, L::French, L::Portuguese, L::Russian, L::Arabic, L::Chinese, L::Japanese, L::Hindi] {
            let other = versions(translated(l).unwrap());
            assert!(!other.is_empty(), "{}", l.code());
            for o in &other {
                let e = english.iter().find(|e| version_id(&e.title) == version_id(&o.title)).unwrap_or_else(|| panic!("{}: {} is not an English version", l.code(), o.title));
                // Turkish and Spanish are kept complete. The other languages are translated when the user asks: until then
                // they may lack lines (such a version shows in English), but never have more than the English one.
                if matches!(l, L::Turkish | L::Spanish) {
                    assert!(complete(o, e), "{} {}", l.code(), o.title);
                } else {
                    assert!(o.groups.len() <= e.groups.len() && o.groups.iter().map(|g| g.items.len()).sum::<usize>() <= e.groups.iter().map(|g| g.items.len()).sum::<usize>(), "{} {}", l.code(), o.title);
                }
            }
            assert_eq!(localized(l).len(), english.len());
        }
    }

    #[test]
    fn the_changelog_that_ships_in_the_program_has_versions_with_groups() {
        let v = versions(TEXT);
        assert!(v.len() >= 5);
        assert!(v.iter().all(|v| !v.groups.is_empty() && v.groups.iter().all(|g| !g.items.is_empty() && !g.name.is_empty())), "every version has named, non-empty groups");
    }

    #[test]
    fn no_change_is_listed_under_two_versions_and_versions_never_repeat_or_go_up() {
        let v = versions(TEXT);
        let mut seen = std::collections::HashSet::new();
        for version in &v {
            for item in version.groups.iter().flat_map(|g| &g.items) {
                assert!(seen.insert(item.clone()), "listed twice: {item}");
            }
        }
        let numbers: Vec<u32> = v.iter().filter_map(|x| x.title.split_whitespace().next()).filter_map(|t| t.rsplit('.').next()).filter_map(|n| n.parse().ok()).collect();
        assert!(numbers.windows(2).all(|w| w[0] > w[1]), "{numbers:?}");
    }
}
