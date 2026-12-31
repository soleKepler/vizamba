//! The accent colour taken from an album cover. The picking itself is `vizamba_core::accent`, shared with the phone.

use iced::Color;

pub use vizamba_core::accent::rgb_to_hsl;

pub use vizamba_core::pictures::decode_limited;

/// The accent for a cover picture (JPEG or PNG bytes), if it has a colour worth using.
#[cfg(test)]
pub fn from_image_bytes(bytes: &[u8]) -> Option<Color> {
    from_image(&decode_limited(bytes)?)
}

/// The accent for an already decoded picture.
pub fn from_image(img: &image::DynamicImage) -> Option<Color> {
    let (h, s, l) = vizamba_core::accent::of_image(img)?;
    Some(crate::theme::hsl(h, s, l))
}

/// How far (degrees) the second colour of a gradient is turned from a colour of this hue.
/// Orange turns towards red; the way it turns goes over within a few degrees at either end of the oranges.
fn second_turn(hue: f32) -> f32 {
    use crate::ui::theme::second as t;
    let outside = (t::ORANGE_FROM - hue).max(hue - t::ORANGE_TO).max(0.0);
    t::TURN * (2.0 * (outside / t::EDGE).min(1.0) - 1.0)
}

pub fn second_colour(c: Color) -> Color {
    let (h, s, l) = rgb_to_hsl(c.r, c.g, c.b);
    crate::theme::hsl(h + second_turn(h), s, l)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_real_picture_is_decoded() {
        // A tiny PNG: 2x2 solid orange, made with the image crate itself.
        let img = image::RgbImage::from_pixel(2, 2, image::Rgb([230, 120, 20]));
        let mut png = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let c = from_image_bytes(&png).unwrap();
        let (h, _, _) = rgb_to_hsl(c.r, c.g, c.b);
        assert!((20.0..40.0).contains(&h), "hue {h}");
        assert!(from_image_bytes(b"not an image").is_none());
    }

    /// Orange goes with red, not with olive green; every other colour keeps the neighbour it had (the phone's test says the same).
    #[test]
    fn orange_goes_with_red_and_the_others_keep_their_neighbour() {
        let hue = |c: Color| rgb_to_hsl(c.r, c.g, c.b).0;
        for light in [false, true] {
            let [r, g, b] = crate::ui::palette::Own::from_built_in(crate::ui::palette::Style::Vizamba, light).accent;
            let red = hue(second_colour(Color::from_rgb8(r, g, b)));
            assert!(!(5.0..340.0).contains(&red), "light {light}: {red}");
        }
        for h in [15.0, 25.0, 39.0] {
            assert_eq!(second_turn(h), -40.0, "{h}");
        }
        for h in [0.0, 9.0, 45.0, 60.0, 120.0, 210.0, 285.0, 350.0] {
            assert_eq!(second_turn(h), 40.0, "{h}");
        }
    }

    /// While one song's colour fades into the next, the second colour never jumps.
    #[test]
    fn the_second_colour_never_jumps() {
        for i in 0..3600 {
            let (a, b) = (second_turn(i as f32 / 10.0), second_turn((i + 1) as f32 / 10.0));
            assert!((a - b).abs() <= 2.5, "{} {a} {b}", i as f32 / 10.0);
        }
    }
}
