//! Turns the logo files in `Logo Design/Vizamba` into the masks and icons both apps use, the Windows one included.
//!
//! Run it again when the logo files change:
//!
//! ```text
//! cargo run -p vizamba-app --example make_brand
//! ```
//!
//! It needs `rsvg-convert` (to draw the SVG files) and ImageMagick's `magick` (to make the .ico) on the path.
//! (It replaces `scripts/make-brand.py`.)

use std::path::{Path, PathBuf};
use std::process::Command;

/// The artwork's two colours: the light one (the lockup's tile and name) and its dark ink.
const LIGHT: &str = "#f2f2f2";
const INK: &str = "#0a0a0a";

/// A shape of an SVG file: its outline as path data, and its fill.
struct Shape {
    d: String,
    fill: String,
}

/// The value of attribute `name` in the text of a tag (`name="value"`, after a space or at the start).
fn attribute<'a>(attrs: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("{name}=\"");
    let mut from = 0;
    while let Some(at) = attrs[from..].find(&key) {
        let start = from + at;
        let boundary = start == 0 || attrs[..start].ends_with(|c: char| c.is_whitespace());
        if boundary {
            let value = &attrs[start + key.len()..];
            return value.find('"').map(|end| &value[..end]);
        }
        from = start + key.len();
    }
    None
}

/// Every `<path>` and `<polygon>` that has a six-digit `fill`, as path data.
fn shapes(svg: &str) -> Vec<Shape> {
    let mut found = Vec::new();
    let mut rest = svg;
    while let Some(open) = rest.find('<') {
        let tag_start = &rest[open + 1..];
        let Some(close) = tag_start.find('>') else { break };
        let tag = &tag_start[..close];
        rest = &tag_start[close + 1..];
        let (name, attrs) = match tag.split_once(char::is_whitespace) {
            Some((n, a)) => (n, a.trim_end_matches('/')),
            None => continue,
        };
        let fill = attribute(attrs, "fill").filter(|f| f.len() == 7 && f.starts_with('#') && f[1..].chars().all(|c| c.is_ascii_hexdigit()));
        let d = match name {
            "path" => attribute(attrs, "d").map(str::to_string),
            "polygon" => attribute(attrs, "points").map(|pts| {
                let points: Vec<String> = pts
                    .split_whitespace()
                    .map(|p| {
                        let (x, y) = p.split_once(',').unwrap_or((p, ""));
                        format!("{x} {y}")
                    })
                    .collect();
                format!("M {} Z", points.join(" L "))
            }),
            _ => None,
        };
        if let (Some(d), Some(fill)) = (d, fill) {
            found.push(Shape { d, fill: fill.to_string() });
        }
    }
    found
}

/// The numbers in path data (like the regular expression `-?[0-9.]+`).
fn numbers(d: &str) -> Vec<f64> {
    let chars: Vec<char> = d.chars().collect();
    let digit = |c: char| c.is_ascii_digit() || c == '.';
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let starts = digit(chars[i]) || (chars[i] == '-' && chars.get(i + 1).is_some_and(|c| digit(*c)));
        if !starts {
            i += 1;
            continue;
        }
        let from = i;
        i += 1;
        while i < chars.len() && digit(chars[i]) {
            i += 1;
        }
        let text: String = chars[from..i].iter().collect();
        out.push(text.parse().unwrap_or_else(|_| panic!("not a number in a path: {text}")));
    }
    out
}

/// The width and height of a file's `viewBox`.
fn view_box(svg: &str) -> (f64, f64) {
    let inside = svg.split("viewBox=\"").nth(1).and_then(|rest| rest.split('"').next()).expect("a viewBox");
    match numbers(inside)[..] {
        [_, _, w, h] => (w, h),
        _ => panic!("not a viewBox: {inside}"),
    }
}

/// The smallest box round the paths, as left, top, right and bottom. The paths hold only M, L, C and Z, so their
/// numbers are pairs; a curve's handles never reach past its ends in this artwork.
fn bounds(paths: &[&str]) -> (f64, f64, f64, f64) {
    let all: Vec<f64> = paths.iter().flat_map(|d| numbers(d)).collect();
    all.as_chunks::<2>().0.iter().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |(l, t, r, b), p| (l.min(p[0]), t.min(p[1]), r.max(p[0]), b.max(p[1])))
}

/// The square view box with the paths in its middle, their width taking `share` of its side.
fn square_round(paths: &[&str], share: f64) -> [f64; 4] {
    let (l, t, r, b) = bounds(paths);
    let side = (r - l) / share;
    [(l + r - side) / 2.0, (t + b - side) / 2.0, side, side]
}

/// The furthest right of the path's first coordinates (every other number is an x).
fn first_x(d: &str) -> f64 {
    numbers(d).into_iter().step_by(2).fold(f64::MIN, f64::max)
}

fn run(program: &str, args: &[&str]) {
    let status = Command::new(program).args(args).status().unwrap_or_else(|e| panic!("could not run {program}: {e}"));
    assert!(status.success(), "{program} failed");
}

/// Draw `shapes` (path data and fill) seen through `view`, as a PNG `height` pixels high.
fn draw(to: &Path, shapes: &[(&str, &str)], view: [f64; 4], height: u32) {
    let body: String = shapes.iter().map(|(d, fill)| format!("<path d=\"{d}\" fill=\"{fill}\"/>")).collect();
    let [x, y, w, h] = view;
    let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"{x} {y} {w} {h}\">{body}</svg>");
    let tmp = to.with_extension("tmp.svg");
    std::fs::write(&tmp, svg).expect("write svg");
    run("rsvg-convert", &["-h", &height.to_string(), tmp.to_str().unwrap(), "-o", to.to_str().unwrap()]);
    std::fs::remove_file(tmp).ok();
}

fn filled<'a>(paths: &[&'a str], fill: &'a str) -> Vec<(&'a str, &'a str)> {
    paths.iter().map(|d| (*d, fill)).collect()
}

fn paths_of<'a>(shapes: &'a [Shape], fill: &str) -> Vec<&'a str> {
    shapes.iter().filter(|s| s.fill.eq_ignore_ascii_case(fill)).map(|s| s.d.as_str()).collect()
}

fn main() {
    let root: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("project folder");
    let src = root.join("Logo Design/Vizamba");
    let out = root.join("crates/vizamba-app/assets/brand");
    let res = root.join("android/app/src/main/res");
    std::fs::create_dir_all(&out).expect("create the brand folder");

    // The logo: a tile as wide as it is high with the wave on it, then the name.
    let text = std::fs::read_to_string(src.join("vizamba-logo.svg")).expect("read the logo");
    let (width, height) = view_box(&text);
    let logo = shapes(&text);
    let (symbol, name): (Vec<&Shape>, Vec<&Shape>) = logo.iter().partition(|s| first_x(&s.d) <= height);
    let plate: Vec<&str> = symbol.iter().filter(|s| s.fill.eq_ignore_ascii_case(LIGHT)).map(|s| s.d.as_str()).collect();
    let mark: Vec<&str> = symbol.iter().filter(|s| s.fill.eq_ignore_ascii_case(INK)).map(|s| s.d.as_str()).collect();
    let word: Vec<&str> = name.iter().map(|s| s.d.as_str()).collect();
    assert!(plate.len() == 1 && mark.len() == 1 && !word.is_empty(), "a tile, a wave and a name: {} {} {}", plate.len(), mark.len(), word.len());
    let whole = [0.0, 0.0, width, height];
    for (file, paths) in [("plate", &plate), ("mark", &mark), ("word", &word)] {
        draw(&out.join(format!("{file}.png")), &filled(paths, "#000000"), whole, 160);
    }
    let lockup: Vec<(&str, &str)> = logo.iter().map(|s| (s.d.as_str(), s.fill.as_str())).collect();
    draw(&res.join("drawable-nodpi/logo_wordmark.png"), &lockup, whole, 96);

    // The app's icon is the light wave on the dark tile.
    let text = std::fs::read_to_string(src.join("vizamba-symbol-black.svg")).expect("read the symbol");
    let (side, _) = view_box(&text);
    let symbol = shapes(&text);
    let (tile, wave) = (paths_of(&symbol, INK), paths_of(&symbol, LIGHT));
    assert!(tile.len() == 1 && wave.len() == 1, "a tile and a wave: {} {}", tile.len(), wave.len());
    let square = [0.0, 0.0, side, side];
    draw(&out.join("icon_tile.png"), &filled(&tile, "#000000"), square, 128);
    draw(&out.join("icon_mark.png"), &filled(&wave, "#000000"), square, 128);
    let icon: Vec<(&str, &str)> = symbol.iter().map(|s| (s.d.as_str(), s.fill.as_str())).collect();
    draw(&root.join("packaging/vizamba.png"), &icon, square, 256);
    let mut sizes: Vec<String> = Vec::new();
    for s in [16, 24, 32, 48, 64, 128, 256] {
        let p = out.join(format!("icon{s}.png"));
        draw(&p, &icon, square, s);
        sizes.push(p.to_string_lossy().into_owned());
    }
    let ico = root.join("packaging/windows/vizamba.ico").to_string_lossy().into_owned();
    let mut args: Vec<&str> = sizes.iter().map(String::as_str).collect();
    args.push(&ico);
    run("magick", &args);
    for p in &sizes {
        std::fs::remove_file(p).ok();
    }

    // Android's launcher icon is 108 dp with 72 dp of it seen: the tile takes those 72, the ground is a colour
    // (`ic_launcher_background`), and only the wave is drawn. 432 px is xxxhdpi.
    let margin = side / 4.0;
    let adaptive = [-margin, -margin, side + 2.0 * margin, side + 2.0 * margin];
    draw(&res.join("mipmap-xxxhdpi/ic_launcher_foreground.png"), &filled(&wave, LIGHT), adaptive, 432);
    draw(&res.join("mipmap-xxxhdpi/ic_launcher_monochrome.png"), &filled(&wave, "#ffffff"), adaptive, 432);
    // The notification's icon (22 of its 24 dp) and the picture a widget shows while nothing plays.
    let close = square_round(&wave, 22.0 / 24.0);
    draw(&res.join("drawable-nodpi/ic_notification.png"), &filled(&wave, "#ffffff"), close, 96);
    draw(&res.join("drawable-nodpi/logo_symbol.png"), &filled(&wave, LIGHT), close, 256);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_are_read_with_their_fills() {
        let svg = r##"<svg><path d="M 1 2 L 3 4 Z" fill="#FFF8EB"/><polygon points="0,0 10,0 10,5" fill="#020402"/><path d="M 9 9" /><rect fill="#123456"/></svg>"##;
        let s = shapes(svg);
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].d.as_str(), s[0].fill.as_str()), ("M 1 2 L 3 4 Z", "#FFF8EB"));
        assert_eq!(s[1].d, "M 0 0 L 10 0 L 10 5 Z");
    }

    #[test]
    fn a_square_is_put_round_the_paths() {
        assert_eq!(view_box(r##"<svg viewBox="0 0 785.993 136">"##), (785.993, 136.0));
        assert_eq!(bounds(&["M 2 4 L 10 8 Z"]), (2.0, 4.0, 10.0, 8.0));
        assert_eq!(square_round(&["M 2 4 L 10 8 Z"], 0.5), [-2.0, -2.0, 16.0, 16.0]);
    }

    #[test]
    fn the_furthest_first_coordinate_decides_which_side_a_shape_is_on() {
        assert_eq!(first_x("M 10 20 L 250.5 30 L -5 7"), 250.5);
        assert_eq!(numbers("M12-5.5l.5 3"), vec![12.0, -5.5, 0.5, 3.0]);
    }
}
