//! Generated playlist covers, made from the covers of the albums its songs come from.
//! Pure rules (no widgets), so they are tested on their own.

/// What a generated cover looks like.
#[derive(Debug, Clone, PartialEq)]
pub enum Mosaic {
    /// No song has a cover.
    Empty,
    /// One cover.
    Single(String),
    /// A 2x2 grid, row by row.
    Grid([String; 4]),
    /// A 2x2 grid whose last square is a 2x2 grid of its own: three covers, then four small ones.
    Nested { big: [String; 3], small: [String; 4] },
}

/// Covers needed to fill the richest layout.
pub const MOST_COVERS: usize = 7;

/// The different covers of these songs, in the order they first appear.
pub fn distinct_covers<'a>(covers: impl IntoIterator<Item = Option<&'a str>>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in covers.into_iter().flatten() {
        if !out.iter().any(|x| x == c) {
            out.push(c.to_string());
            if out.len() == MOST_COVERS {
                break;
            }
        }
    }
    out
}

/// One cover is shown alone; two to six fill a 2x2 grid (repeating covers when there are fewer
/// than four); seven or more make the grid with a grid in its last square.
pub fn plan(covers: &[String]) -> Mosaic {
    let get = |i: usize| covers[i % covers.len()].clone();
    match covers.len() {
        0 => Mosaic::Empty,
        1 => Mosaic::Single(covers[0].clone()),
        2 => Mosaic::Grid([get(0), get(1), get(1), get(0)]), // a checkerboard
        3 => Mosaic::Grid([get(0), get(1), get(2), get(0)]),
        4..=6 => Mosaic::Grid([get(0), get(1), get(2), get(3)]),
        _ => Mosaic::Nested { big: [get(0), get(1), get(2)], small: [get(3), get(4), get(5), get(6)] },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("c{i}")).collect()
    }

    #[test]
    fn the_layout_follows_how_many_covers_there_are() {
        assert_eq!(plan(&[]), Mosaic::Empty);
        assert_eq!(plan(&ids(1)), Mosaic::Single("c0".into()));
        let two = plan(&ids(2));
        assert_eq!(two, Mosaic::Grid(["c0".into(), "c1".into(), "c1".into(), "c0".into()]));
        assert!(matches!(plan(&ids(3)), Mosaic::Grid(_)));
        assert_eq!(plan(&ids(5)), Mosaic::Grid(["c0".into(), "c1".into(), "c2".into(), "c3".into()]));
        let Mosaic::Nested { big, small } = plan(&ids(9)) else { panic!("nested expected") };
        assert_eq!(big, ["c0", "c1", "c2"].map(String::from));
        assert_eq!(small, ["c3", "c4", "c5", "c6"].map(String::from));
    }

    #[test]
    fn covers_are_the_different_ones_in_order_and_capped() {
        let songs = [Some("a"), None, Some("b"), Some("a"), Some("c"), Some("b")];
        assert_eq!(distinct_covers(songs), ["a", "b", "c"]);
        let many: Vec<Option<&str>> = ["a", "b", "c", "d", "e", "f", "g", "h", "i"].into_iter().map(Some).collect();
        assert_eq!(distinct_covers(many).len(), MOST_COVERS);
        assert!(distinct_covers([None, None]).is_empty());
    }
}
