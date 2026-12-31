use std::collections::HashMap;
use std::sync::OnceLock;

const MARK: &[u8] = include_bytes!("../assets/brand/mark.png");
const PLATE: &[u8] = include_bytes!("../assets/brand/plate.png");
const WORD: &[u8] = include_bytes!("../assets/brand/word.png");
const ICON_TILE: &[u8] = include_bytes!("../assets/brand/icon_tile.png");
const ICON_MARK: &[u8] = include_bytes!("../assets/brand/icon_mark.png");

const LIGHT: [u8; 3] = [242, 242, 242];
const INK: [u8; 3] = [10, 10, 10];

struct Mask {
    w: u32,
    h: u32,
    alpha: Vec<u8>,
}

fn decode(bytes: &[u8]) -> Mask {
    let img = image::load_from_memory(bytes).map(|i| i.to_rgba8()).unwrap_or_else(|_| image::RgbaImage::new(1, 1));
    Mask { w: img.width(), h: img.height(), alpha: img.pixels().map(|p| p.0[3]).collect() }
}

struct Masks {
    mark: Mask,
    plate: Mask,
    word: Mask,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    icon_tile: Mask,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    icon_mark: Mask,
}

fn masks() -> &'static Masks {
    static M: OnceLock<Masks> = OnceLock::new();
    M.get_or_init(|| Masks { mark: decode(MARK), plate: decode(PLATE), word: decode(WORD), icon_tile: decode(ICON_TILE), icon_mark: decode(ICON_MARK) })
}

fn over(dst: &mut [u8; 4], rgb: [u8; 3], a: u8) {
    let sa = a as f32 / 255.0;
    let da = dst[3] as f32 / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 0.0 {
        return;
    }
    for k in 0..3 {
        dst[k] = ((rgb[k] as f32 * sa + dst[k] as f32 * da * (1.0 - sa)) / out_a).round() as u8;
    }
    dst[3] = (out_a * 255.0).round() as u8;
}

pub fn aspect() -> f32 {
    let m = masks();
    m.mark.w as f32 / m.mark.h as f32
}

/// The mask made `w` x `h` with a filter that averages: the drawing's own shrinking is too coarse for slanted edges.
fn sized(mask: &Mask, w: u32, h: u32) -> Vec<u8> {
    let full = image::GrayImage::from_raw(mask.w, mask.h, mask.alpha.clone()).unwrap_or_default();
    if (w, h) == (mask.w, mask.h) {
        return full.into_raw();
    }
    image::imageops::resize(&full, w, h, image::imageops::FilterType::Lanczos3).into_raw()
}

/// The logo, or its tile alone, `height` pixels high (never more than the artwork's own 160).
pub fn logo(accent: Option<[u8; 3]>, symbol_only: bool, height: u32) -> (u32, u32, Vec<u8>) {
    let m = masks();
    let h = height.clamp(1, m.mark.h);
    let full = (m.mark.w as f32 * h as f32 / m.mark.h as f32).round().max(1.0) as u32;
    let w = if symbol_only { h } else { full };
    let (plate, mark, word) = (sized(&m.plate, full, h), sized(&m.mark, full, h), sized(&m.word, full, h));
    // Vizamba's logo is a light tile and name with a dark wave; in another theme it takes the theme's words and background, so it
    // shows on a light one.
    let theme = crate::ui::palette::pal();
    let own = theme == crate::ui::palette::VIZAMBA;
    let bytes = |c: iced::Color| {
        let [r, g, b, _] = c.into_rgba8();
        [r, g, b]
    };
    let body = accent.unwrap_or(if own { LIGHT } else { bytes(theme.text_primary) });
    let detail = if own { INK } else { bytes(theme.bg_base) };
    let mut out = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let at = (y * full + x) as usize;
            let mut px = [0u8; 4];
            over(&mut px, body, plate[at]);
            over(&mut px, detail, mark[at]);
            over(&mut px, body, word[at]);
            let o = ((y * w + x) * 4) as usize;
            out[o..o + 4].copy_from_slice(&px);
        }
    }
    (w, h, out)
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn icon(size: u32) -> Vec<u8> {
    let m = masks();
    let mut full = image::RgbaImage::new(m.icon_tile.w, m.icon_tile.h);
    for (i, px) in full.pixels_mut().enumerate() {
        let mut p = [0u8; 4];
        over(&mut p, INK, m.icon_tile.alpha[i]);
        over(&mut p, LIGHT, m.icon_mark.alpha[i]);
        *px = image::Rgba(p);
    }
    image::imageops::resize(&full, size, size, image::imageops::FilterType::Lanczos3).into_raw()
}

#[derive(Default)]
pub struct Cache {
    items: HashMap<(Option<[u8; 3]>, bool, u32), iced::widget::image::Handle>,
}

impl Cache {
    /// Forget the pictures (the theme changed).
    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn handle(&mut self, accent: Option<[u8; 3]>, symbol_only: bool, height: u32) -> iced::widget::image::Handle {
        let accent = accent.map(|c| [c[0] & 0xFC, c[1] & 0xFC, c[2] & 0xFC]);
        if self.items.len() > 24 {
            self.items.clear();
        }
        self.items
            .entry((accent, symbol_only, height))
            .or_insert_with(|| {
                let (w, h, px) = logo(accent, symbol_only, height);
                iced::widget::image::Handle::from_rgba(w, h, px)
            })
            .clone()
    }
}

pub fn window_icon() -> Option<iced::window::Icon> {
    let src = image::load_from_memory(include_bytes!("../../../packaging/vizamba.png")).ok()?.to_rgba8();
    let side = src.width();
    let inner = (side as f32 * crate::ui::theme::tint::WINDOW_ICON_FILL) as u32;
    let small = image::imageops::resize(&src, inner, inner, image::imageops::FilterType::Lanczos3);
    let mut canvas = image::RgbaImage::new(side, side);
    image::imageops::overlay(&mut canvas, &small, ((side - inner) / 2) as i64, ((side - inner) / 2) as i64);
    iced::window::icon::from_rgba(canvas.into_raw(), side, side).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_logo_is_a_light_tile_with_a_dark_wave_and_a_light_name() {
        let (w, h, px) = logo(None, false, 160);
        assert_eq!((w * 4 * h) as usize, px.len());
        let pixel = |x: u32, y: u32| &px[((y * w + x) * 4) as usize..][..4];
        assert!(w > h * 4, "the wordmark is wide");
        let has = |pred: &dyn Fn(&[u8]) -> bool| (0..h).any(|y| (0..w).any(|x| pred(pixel(x, y))));
        assert!(has(&|p| p[3] == 255 && p[..3] == LIGHT), "light pixels exist");
        assert!(has(&|p| p[3] == 255 && p[..3] == INK), "dark wave pixels exist");
        let (sw, sh, _) = logo(None, true, 160);
        assert_eq!(sw, sh, "the symbol alone is square");
        let (w, h, small) = logo(None, false, 24);
        assert_eq!((w, h, small.len()), (139, 24, 139 * 24 * 4), "made at the size it is shown");
        assert_eq!(logo(None, false, 999).1, 160, "never larger than the artwork");
        let (_, _, tinted) = logo(Some([200, 80, 228]), false, 160);
        assert!(tinted.chunks(4).any(|p| p[3] == 255 && p[..3] == [200, 80, 228]), "accent pixels exist");
    }

    #[test]
    fn the_icon_is_the_dark_tile_with_a_light_wave_at_any_size() {
        let px = icon(32);
        assert_eq!(px.len(), 32 * 32 * 4);
        let tile = px.chunks(4).filter(|p| p[3] > 250 && p[0] < 20).count();
        let wave = px.chunks(4).filter(|p| p[3] > 250 && p[0] > 230).count();
        assert!(tile > 700 && wave > 40 && wave < tile / 4, "tile {tile}, wave {wave}");
        assert!(px[3] < 250, "the corner is rounded");
    }
}
