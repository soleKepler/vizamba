#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Glyph {
    Previous,
    Play,
    Pause,
    Next,
    Star,
    StarFilled,
}

const SUPER: usize = 4;
const LIGHT: [u8; 3] = [236, 236, 236];
const HALO: [u8; 3] = [24, 24, 24];
const HALO_ALPHA: f32 = 0.8;
const HALO_RADIUS: f32 = 0.045;

type Point = (f32, f32);

fn inside(poly: &[Point], p: Point) -> bool {
    let mut hit = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[j]);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 {
            hit = !hit;
        }
        j = i;
    }
    hit
}

fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<Point> {
    vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

fn star(scale: f32) -> Vec<Point> {
    let (cx, cy) = (0.5, 0.54);
    (0..10)
        .map(|i| {
            let angle = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
            let r = if i % 2 == 0 { 0.42 } else { 0.18 } * scale;
            (cx + r * angle.cos(), cy + r * angle.sin())
        })
        .collect()
}

fn mask_at(glyph: Glyph, p: Point) -> bool {
    match glyph {
        Glyph::Play => inside(&[(0.30, 0.18), (0.30, 0.82), (0.80, 0.50)], p),
        Glyph::Pause => inside(&rect(0.24, 0.20, 0.44, 0.80), p) || inside(&rect(0.56, 0.20, 0.76, 0.80), p),
        Glyph::Next => inside(&[(0.18, 0.20), (0.18, 0.80), (0.64, 0.50)], p) || inside(&rect(0.68, 0.20, 0.82, 0.80), p),
        Glyph::Previous => inside(&[(0.82, 0.20), (0.82, 0.80), (0.36, 0.50)], p) || inside(&rect(0.18, 0.20, 0.32, 0.80), p),
        Glyph::StarFilled => inside(&star(1.0), p),
        Glyph::Star => inside(&star(1.0), p) && !inside(&star(0.52), p),
    }
}

pub fn render(glyph: Glyph, size: u32) -> Vec<u8> {
    let n = size as usize;
    let big = n * SUPER;
    let mut shape = vec![false; big * big];
    for y in 0..big {
        for x in 0..big {
            shape[y * big + x] = mask_at(glyph, ((x as f32 + 0.5) / big as f32, (y as f32 + 0.5) / big as f32));
        }
    }
    let reach = (HALO_RADIUS * big as f32).ceil() as isize;
    let mut halo = vec![false; big * big];
    for y in 0..big as isize {
        for x in 0..big as isize {
            'search: for dy in -reach..=reach {
                for dx in -reach..=reach {
                    if dx * dx + dy * dy > reach * reach {
                        continue;
                    }
                    let (sx, sy) = (x + dx, y + dy);
                    if sx >= 0 && sy >= 0 && (sx as usize) < big && (sy as usize) < big && shape[sy as usize * big + sx as usize] {
                        halo[y as usize * big + x as usize] = true;
                        break 'search;
                    }
                }
            }
        }
    }
    let mut out = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let (mut light, mut dark) = (0.0f32, 0.0f32);
            for sy in 0..SUPER {
                for sx in 0..SUPER {
                    let at = (y * SUPER + sy) * big + x * SUPER + sx;
                    if shape[at] {
                        light += 1.0;
                    } else if halo[at] {
                        dark += 1.0;
                    }
                }
            }
            let samples = (SUPER * SUPER) as f32;
            let (l, d) = (light / samples, dark / samples * HALO_ALPHA);
            let alpha = l + d * (1.0 - l);
            if alpha > 0.0 {
                for c in 0..3 {
                    let colour = (LIGHT[c] as f32 * l + HALO[c] as f32 * d * (1.0 - l)) / alpha;
                    out[(y * n + x) * 4 + c] = colour.round() as u8;
                }
            }
            out[(y * n + x) * 4 + 3] = (alpha * 255.0).round() as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn covered(px: &[u8]) -> usize {
        px.chunks(4).filter(|p| p[3] > 200 && p[0] > 200).count()
    }

    #[test]
    fn every_glyph_is_drawn_inside_its_square_with_light_ink() {
        for g in [Glyph::Previous, Glyph::Play, Glyph::Pause, Glyph::Next, Glyph::Star, Glyph::StarFilled] {
            let px = render(g, 32);
            assert_eq!(px.len(), 32 * 32 * 4);
            assert!(covered(&px) > 40, "{g:?}");
            assert!(px[3] < 50 && px[px.len() - 1] < 50, "{g:?}: the corners stay empty");
        }
    }

    #[test]
    fn a_filled_star_has_more_ink_than_an_outline_and_pause_differs_from_play() {
        let (outline, filled) = (covered(&render(Glyph::Star, 32)), covered(&render(Glyph::StarFilled, 32)));
        assert!(filled > outline + 60, "{filled} {outline}");
        assert_ne!(render(Glyph::Play, 32), render(Glyph::Pause, 32));
        assert_ne!(render(Glyph::Next, 32), render(Glyph::Previous, 32));
    }

    #[test]
    fn the_ink_has_a_dark_halo_so_it_shows_on_a_light_taskbar_too() {
        let px = render(Glyph::StarFilled, 32);
        assert!(px.chunks(4).any(|p| p[3] > 60 && p[3] < 200 && p[0] < 120), "a dark edge exists");
    }
}
