#[cfg(test)]
mod tests {
    #[test]
    fn every_icon_only_button_has_a_tooltip() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut bare = Vec::new();
        for entry in std::fs::read_dir(&src).unwrap().flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "rs") || path.file_name().is_some_and(|n| n == "a11y.rs" || n == "theme.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let lines: Vec<&str> = text.lines().collect();
            for (i, line) in lines.iter().enumerate() {
                if !(line.contains("icon_button(") || line.contains("icon_button_of(")) || line.trim_start().starts_with("//") {
                    continue;
                }
                let from = i.saturating_sub(1);
                let window = lines[from..(i + 9).min(lines.len())].join("\n");
                if !["tip(", "tip_at(", "cut_tip(", "tooltip("].iter().any(|t| window.contains(t)) {
                    bare.push(format!("{}:{}: {}", path.file_name().unwrap().to_string_lossy(), i + 1, line.trim()));
                }
            }
        }
        assert!(bare.is_empty(), "icon-only buttons with no tooltip:\n{}", bare.join("\n"));
    }
}
