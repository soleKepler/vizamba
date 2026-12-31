/// Hue (degrees), saturation and lightness (0..1).
pub type Hsl = (f32, f32, f32);

pub fn rgb_to_hsl(r: f32, g: f32, b: f32) -> Hsl {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    let d = max - min;
    if d < 1e-6 {
        return (0.0, 0.0, l);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs());
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h * 60.0, s, l)
}

pub fn hsl_to_rgb((h, s, l): Hsl) -> [f32; 3] {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    [r + m, g + m, b + m]
}

const BINS: usize = 24; // 15 degrees each

/// The dominant vivid hue of some pixels (r, g, b as 0..1), or `None` for a picture with no
/// real colour (grayscale, nearly black or white).
pub fn dominant(pixels: impl Iterator<Item = [f32; 3]>) -> Option<Hsl> {
    // Per hue bin: total weight, and weighted sums of hue direction, saturation, lightness.
    let mut bins = [(0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32); BINS];
    let mut count = 0usize;
    for [r, g, b] in pixels {
        count += 1;
        let (h, s, l) = rgb_to_hsl(r, g, b);
        if !(0.12..=0.92).contains(&l) {
            continue; // near black or white says nothing about the hue
        }
        let w = s.powf(1.5) * (1.0 - (2.0 * l - 1.0).abs());
        if w <= 0.0 {
            continue;
        }
        let k = ((h / 360.0 * BINS as f32) as usize).min(BINS - 1);
        let rad = h.to_radians();
        let e = &mut bins[k];
        *e = (e.0 + w, e.1 + w * rad.cos(), e.2 + w * rad.sin(), e.3 + w * s, e.4 + w * l);
    }
    let (w, c, s_, sat, light) = *bins.iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
    if count == 0 || w < 0.02 * count as f32 {
        return None;
    }
    Some((s_.atan2(c).to_degrees().rem_euclid(360.0), sat / w, light / w))
}

/// The colour of the brightest part of a picture that has no dominant hue (a dark or dull
/// cover): the pixel with the highest brightness (its largest channel) among the ones that
/// keep a little colour, else the brightest pixel of all. `None` for an empty picture.
pub fn brightest(pixels: impl Iterator<Item = [f32; 3]>) -> Option<Hsl> {
    let mut best_tinted: Option<([f32; 3], f32)> = None;
    let mut best_any: Option<([f32; 3], f32)> = None;
    for p in pixels {
        let v = p[0].max(p[1]).max(p[2]);
        let (_, s, _) = rgb_to_hsl(p[0], p[1], p[2]);
        if best_any.is_none_or(|(_, b)| v > b) {
            best_any = Some((p, v));
        }
        if s >= BRIGHTEST_MIN_SAT && best_tinted.is_none_or(|(_, b)| v > b) {
            best_tinted = Some((p, v));
        }
    }
    let ([r, g, b], _) = best_tinted.or(best_any)?;
    Some(rgb_to_hsl(r, g, b))
}

/// Saturation a pixel needs to count as "a colour" when the brightest one is looked for.
const BRIGHTEST_MIN_SAT: f32 = 0.2;

/// Like `readable`, for a colour that was found by brightness: its own saturation is kept (a
/// grey cover gives a light grey, never an invented hue); only the lightness is pulled into range.
pub fn readable_keeping_saturation((h, s, l): Hsl) -> Hsl {
    (h, s.min(0.9), l.clamp(0.58, 0.70))
}

/// Pull a colour toward something that is readable as text and lines on black.
pub fn readable((h, s, l): Hsl) -> Hsl {
    (h, s.clamp(0.55, 0.9), l.clamp(0.58, 0.70))
}

/// The lightest of Vizamba's black surfaces (`bg.overlay`, #121212).
const WORDS_GROUND: f32 = 0x12 as f32 / 255.0;
/// What words need against it (WCAG).
const WORDS_CONTRAST: f32 = 4.5;

fn luminance([r, g, b]: [f32; 3]) -> f32 {
    let lin = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

/// Words in the accent need 4.5 : 1 even on the lightest black surface; some blues are under it, so they are lightened.
fn readable_as_words((h, s, mut l): Hsl) -> Hsl {
    let ground = luminance([WORDS_GROUND; 3]) + 0.05;
    while (luminance(hsl_to_rgb((h, s, l))) + 0.05) / ground < WORDS_CONTRAST && l < 0.94 {
        l += 0.02;
    }
    (h, s, l)
}

/// The accent for an already decoded picture, as hue, saturation and lightness. `None` only for an empty picture.
pub fn of_image(img: &image::DynamicImage) -> Option<Hsl> {
    let img = img.thumbnail(32, 32).to_rgb8();
    let px = || img.pixels().map(|p| [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0]);
    Some(readable_as_words(match dominant(px()) {
        Some(hsl) => readable(hsl),
        // No dominant hue (a dark, grey or dull cover): its brightest colour, so a card is never left plain.
        None => readable_keeping_saturation(brightest(px())?),
    }))
}

/// The accent for a picture given as its pixels, `0xAARRGGBB` row by row (what a phone's bitmap hands over).
pub fn of_argb(pixels: &[u32], width: u32, height: u32) -> Option<Hsl> {
    if width == 0 || height == 0 || pixels.len() != width as usize * height as usize {
        return None;
    }
    let img = image::RgbImage::from_fn(width, height, |x, y| {
        let p = pixels[y as usize * width as usize + x as usize];
        image::Rgb([(p >> 16) as u8, (p >> 8) as u8, p as u8])
    });
    of_image(&image::DynamicImage::ImageRgb8(img))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(r: f32, g: f32, b: f32, n: usize) -> Vec<[f32; 3]> {
        vec![[r, g, b]; n]
    }

    fn contrast_on(rgb: [f32; 3], ground: f32) -> f32 {
        let lin = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        let lum = 0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) + 0.0722 * lin(rgb[2]);
        (lum + 0.05) / (lin(ground) + 0.05)
    }

    #[test]
    fn a_red_cover_gives_a_red_accent() {
        let (h, s, _) = dominant(solid(0.8, 0.1, 0.1, 100).into_iter()).unwrap();
        assert!(h < 10.0 || h > 350.0, "hue {h}");
        assert!(s > 0.7);
    }

    #[test]
    fn the_vivid_colour_beats_a_larger_dull_one() {
        let mut px = solid(0.45, 0.5, 0.45, 80); // a dull grey-green
        px.extend(solid(0.1, 0.3, 0.9, 40)); // a vivid blue
        let (h, _, _) = dominant(px.into_iter()).unwrap();
        assert!((215.0..235.0).contains(&h), "hue {h}");
    }

    #[test]
    fn covers_without_colour_give_nothing() {
        assert!(dominant(solid(0.5, 0.5, 0.5, 100).into_iter()).is_none()); // grey
        assert!(dominant(solid(0.02, 0.02, 0.05, 100).into_iter()).is_none()); // nearly black
        assert!(dominant(solid(0.98, 0.98, 0.95, 100).into_iter()).is_none()); // nearly white
        assert!(dominant(std::iter::empty()).is_none());
    }

    #[test]
    fn a_dark_cover_gives_its_brightest_colour() {
        // Mostly near black, a small orange patch and a white highlight: the orange wins over the white.
        let mut px = solid(0.03, 0.03, 0.04, 400);
        px.extend(solid(0.9, 0.4, 0.1, 3));
        px.extend(solid(1.0, 1.0, 1.0, 2));
        assert!(dominant(px.clone().into_iter()).is_none());
        let (h, s, _) = brightest(px.into_iter()).unwrap();
        assert!((10.0..35.0).contains(&h) && s > 0.5, "hue {h} sat {s}");
    }

    #[test]
    fn a_grey_cover_gives_a_light_grey_not_an_invented_hue() {
        let mut px = solid(0.2, 0.2, 0.2, 50);
        px.extend(solid(0.6, 0.6, 0.6, 5));
        let (_, s, l) = readable_keeping_saturation(brightest(px.into_iter()).unwrap());
        assert!(s < 0.05, "sat {s}");
        assert!((0.58..=0.70).contains(&l));
        assert!(brightest(std::iter::empty()).is_none());
    }

    #[test]
    fn every_picture_gets_an_accent() {
        for rgb in [[10u8, 10, 12], [128, 128, 128], [250, 250, 250]] {
            let img = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(4, 4, image::Rgb(rgb)));
            assert!(of_image(&img).is_some(), "{rgb:?}");
        }
    }

    #[test]
    fn the_result_is_always_readable_on_black() {
        for hsl in [(10.0, 0.2, 0.1), (200.0, 1.0, 0.95), (300.0, 0.6, 0.4)] {
            let (_, s, l) = readable(hsl);
            assert!((0.55..=0.9).contains(&s) && (0.58..=0.70).contains(&l));
        }
    }

    #[test]
    fn words_in_a_covers_accent_read_on_the_lightest_black_surface() {
        // Every hue, the dull and the vivid: blues are the ones that fall short without a lift.
        for hue in 0..36 {
            for sat in [0.1, 0.9] {
                let [r, g, b] = hsl_to_rgb((hue as f32 * 10.0, sat, 0.5));
                let img = image::RgbImage::from_pixel(4, 4, image::Rgb([(r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8]));
                let accent = of_image(&image::DynamicImage::ImageRgb8(img)).unwrap();
                let c = contrast_on(hsl_to_rgb(accent), 0x12 as f32 / 255.0);
                assert!(c >= 4.5, "hue {} sat {sat}: {c}", hue * 10);
            }
        }
    }

    #[test]
    fn a_bitmaps_pixels_give_the_same_accent_as_the_picture() {
        // The phone hands over pixels, the computer a decoded picture: a teal cover with a blue disc, for both.
        let (w, h) = (64u32, 64u32);
        let colour = |x: u32, y: u32| if (x as i32 - 32).pow(2) + (y as i32 - 32).pow(2) < 200 { [70u8, 150, 235] } else { [30, 170, 160] };
        let img = image::RgbImage::from_fn(w, h, |x, y| image::Rgb(colour(x, y)));
        let argb: Vec<u32> = (0..h).flat_map(|y| (0..w).map(move |x| {
            let [r, g, b] = colour(x, y);
            0xFF00_0000 | (r as u32) << 16 | (g as u32) << 8 | b as u32
        })).collect();
        assert_eq!(of_argb(&argb, w, h), of_image(&image::DynamicImage::ImageRgb8(img)));
        assert!(of_argb(&argb, w, h + 1).is_none());
        assert!(of_argb(&[], 0, 0).is_none());
    }
}
