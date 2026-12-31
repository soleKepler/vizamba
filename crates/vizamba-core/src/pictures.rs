//! Pictures from the server and the internet: read within limits, and told apart from the server's "no picture" picture.

pub use image;

/// A picture decoded within limits: a small file that claims a huge size is refused, so it can never exhaust the memory.
pub fn decode_limited(bytes: &[u8]) -> Option<image::DynamicImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().ok()
}

/// Whether this is the grey silhouette a server (Navidrome) sends for an artist it has no picture of, instead of saying so.
/// Told by what it is made of: only flat light greys, mostly one pale one with a darker figure on it. A best effort.
pub fn is_silhouette(bytes: &[u8]) -> bool {
    let Some(picture) = decode_limited(bytes) else { return false };
    let small = picture.thumbnail(32, 32).to_rgb8();
    let total = (small.width() * small.height()).max(1) as f32;
    let (mut grey, mut pale, mut figure) = (0u32, 0u32, 0u32);
    for p in small.pixels() {
        let [r, g, b] = p.0;
        if r.max(g).max(b) - r.min(g).min(b) <= 24 && r.min(g).min(b) >= 130 {
            grey += 1;
            if (205..=235).contains(&r) {
                pale += 1;
            } else if (140..=204).contains(&r) {
                figure += 1;
            }
        }
    }
    grey as f32 / total >= 0.99 && pale as f32 / total >= 0.65 && figure as f32 / total >= 0.03
}

/// A picture cut to a square (from the top of an upright one, where faces are) and made `side` pixels, for lists.
pub fn square(bytes: &[u8], side: u32) -> Option<Vec<u8>> {
    let picture = decode_limited(bytes)?;
    let (w, h) = (picture.width(), picture.height());
    let cut = w.min(h).max(1);
    let small = picture.crop_imm((w - cut.min(w)) / 2, 0, cut, cut).resize_exact(side, side, image::imageops::FilterType::Triangle).to_rgb8();
    let mut out = std::io::Cursor::new(Vec::new());
    small.write_to(&mut out, image::ImageFormat::Jpeg).ok()?;
    Some(out.into_inner())
}

/// How a picture lies in a box `box_w` x `box_h` behind an artist's name: the width it is drawn at (as high as the box), and
/// the part of the picture shown there as `(x, y, width, height)` in its own pixels. Never stretched. A picture narrower than
/// the box at its whole height may be enlarged by `zoom`, which cuts its bottom; a wider one is cut evenly at the sides.
pub fn backdrop_fit(w: u32, h: u32, box_w: f32, box_h: f32, zoom: f32) -> (f32, (u32, u32, u32, u32)) {
    let (wf, hf) = (w.max(1) as f32, h.max(1) as f32);
    let whole = box_h * wf / hf;
    let drawn = if whole >= box_w { box_w } else { (whole * zoom).min(box_w) };
    let scale = (drawn / wf).max(box_h / hf);
    let cw = ((drawn / scale).round() as u32).clamp(1, w.max(1));
    let ch = ((box_h / scale).round() as u32).clamp(1, h.max(1));
    (drawn, ((w.max(1) - cw) / 2, 0, cw, ch))
}

/// How far down a picture its cut starts, where a portrait's face is.
const FACES_AT: f32 = 1.0 / 6.0;

/// The part of a picture that fills a box `box_w` x `box_h`, as `(x, y, width, height)` in its own pixels: cut, never
/// stretched, from the height where faces are. None when filling the box would enlarge it more than `most` times.
pub fn across_fit(w: u32, h: u32, box_w: f32, box_h: f32, most: f32) -> Option<(u32, u32, u32, u32)> {
    let (w, h) = (w.max(1), h.max(1));
    let scale = (box_w / w as f32).max(box_h / h as f32).max(f32::EPSILON);
    if scale > most {
        return None;
    }
    let cut = |side: f32, whole: u32| ((side / scale).round().max(1.0) as u32).min(whole);
    let (cw, ch) = (cut(box_w, w), cut(box_h, h));
    Some(((w - cw) / 2, ((h as f32 * FACES_AT) as u32).min(h - ch), cw, ch))
}

/// The mean colours of a picture's left and right edges (their upper three quarters, which is what stays visible), to carry
/// it on to the sides of a box wider than itself.
pub fn edge_colours(bytes: &[u8]) -> Option<([u8; 3], [u8; 3])> {
    let small = decode_limited(bytes)?.thumbnail(64, 64).to_rgb8();
    let (w, h) = small.dimensions();
    let (strip, high) = ((w / 10).max(1), (h * 3 / 4).max(1));
    let mean = |from: u32| {
        let mut sum = [0u32; 3];
        for y in 0..high {
            for x in from..from + strip {
                let p = small.get_pixel(x.min(w - 1), y).0;
                for c in 0..3 {
                    sum[c] += u32::from(p[c]);
                }
            }
        }
        sum.map(|s| (s / (strip * high)) as u8)
    };
    Some((mean(0), mean(w.saturating_sub(strip))))
}

/// The width and height of a picture that decodes within the limits.
pub fn size_of(bytes: &[u8]) -> Option<(u32, u32)> {
    decode_limited(bytes).map(|p| (p.width(), p.height()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(f: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
        let img = image::RgbImage::from_fn(300, 300, |x, y| image::Rgb(f(x, y)));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn a_backdrop_is_fitted_and_never_stretched() {
        // Square, wider box: enlarged a quarter over fitting, the bottom cut.
        assert_eq!(backdrop_fit(1200, 1200, 902.0, 400.0, 1.25), (500.0, (0, 0, 1200, 960)));
        // Wide: fills the box, cut evenly at the sides.
        assert_eq!(backdrop_fit(1920, 600, 902.0, 400.0, 1.25), (902.0, (283, 0, 1353, 600)));
        // A box barely wider than the picture: filled, never past it.
        assert_eq!(backdrop_fit(1000, 1000, 420.0, 400.0, 1.25), (420.0, (0, 0, 1000, 952)));
        for (w, h, bw) in [(1200, 1200, 902.0), (800, 1200, 1600.0), (3000, 700, 360.0)] {
            let (drawn, (_, _, cw, ch)) = backdrop_fit(w, h, bw, 400.0, 1.25);
            assert!((drawn / 400.0 - cw as f32 / ch as f32).abs() < 0.01, "{w}x{h} in {bw}");
        }
    }

    #[test]
    fn a_square_picture_fills_the_page_from_a_sixth_down() {
        let (x, y, w, h) = across_fit(1000, 1000, 1060.0, 336.0, 2.0).unwrap();
        assert_eq!((x, y, w, h), (0, 166, 1000, 317));
        // A wide one is cut at the sides, and never past its foot.
        let (x, y, w, h) = across_fit(1920, 400, 740.0, 240.0, 2.0).unwrap();
        assert_eq!((y, h), (0, 400));
        assert_eq!((x, w), ((1920 - w) / 2, 1233));
        for (w, h) in [(1000, 1000), (800, 1200), (3000, 700), (600, 600)] {
            let (x, y, cw, ch) = across_fit(w, h, 1060.0, 336.0, 2.0).unwrap();
            assert!(x + cw <= w && y + ch <= h, "{w}x{h}");
            assert!((cw as f32 / ch as f32 - 1060.0 / 336.0).abs() < 0.02, "{w}x{h}: never stretched");
        }
    }

    #[test]
    fn a_small_picture_is_not_blown_up() {
        assert_eq!(across_fit(600, 600, 1392.0, 336.0, 2.0), None);
        assert!(across_fit(600, 600, 1200.0, 336.0, 2.0).is_some());
    }

    #[test]
    fn edge_colours_come_from_the_two_sides() {
        let two = png(|x, _| if x < 150 { [200, 0, 0] } else { [0, 0, 200] });
        assert_eq!(edge_colours(&two), Some(([200, 0, 0], [0, 0, 200])));
        assert_eq!(edge_colours(b"not a picture"), None);
    }

    #[test]
    fn the_servers_silhouette_is_told_from_real_pictures() {
        // As Navidrome draws it: a pale ground with a head and shoulders a little darker.
        let silhouette = png(|x, y| {
            let head = (x as i32 - 150).pow(2) + (y as i32 - 115).pow(2) < 42 * 42;
            let body = (x as i32 - 150).abs() < 80 && (170..225).contains(&y);
            if head || body { [158, 158, 168] } else { [221, 221, 228] }
        });
        assert!(is_silhouette(&silhouette));
        for other in [png(|_, _| [221, 221, 228]), png(|x, _| [(x % 255) as u8; 3]), png(|x, y| [(x % 255) as u8, (y % 255) as u8, 90]), png(|x, _| if x < 60 { [10, 10, 10] } else { [225, 225, 225] })] {
            assert!(!is_silhouette(&other));
        }
        assert!(!is_silhouette(b"not a picture"));
    }
}
