use std::sync::Mutex;

use image::AnimationDecoder;
use vizamba_core::safefile::{self, ImageKind};

use super::pet_art::{Art, Bitmap};
use crate::ui::theme::pet::{OWN_MAX_FRAMES, OWN_MAX_SIDE, OWN_MIN_SIDE};

/// Why a picture cannot be a pet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The file itself was refused (not a picture, too large, a link that leaves its place...).
    File(safefile::Refused),
    /// A JPEG or a WebP: only a PNG strip or a GIF can say which frames there are.
    NotAStrip,
    /// The picture is not as wide as its frames: the width does not divide by the frame count.
    Divides,
    TooManyFrames,
    /// A frame bigger than `OWN_MAX_SIDE` a side.
    TooBig,
    /// A frame smaller than `OWN_MIN_SIDE`.
    TooSmall,
    /// Every frame is empty.
    Empty,
    /// It could not be read as a picture after all.
    Unreadable,
}

/// What the loaded picture is, for the page: how many frames, and whether the count can be changed (a strip) or is the
/// file's own (a GIF).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Info {
    pub frames: usize,
    pub strip: bool,
}

/// The frame count a strip most likely has: as many square frames as fit.
pub fn guess_frames(width: u32, height: u32) -> usize {
    if height == 0 || !width.is_multiple_of(height) {
        return 1;
    }
    ((width / height) as usize).clamp(1, OWN_MAX_FRAMES)
}

/// The size a picture claims, read from its header.
fn claimed(bytes: &[u8]) -> Option<(u32, u32)> {
    image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?.into_dimensions().ok()
}

/// The frames of a strip of `frames` equal parts, cut out of `picture` (a width of `width` and the rest by the height).
pub(super) fn cut_strip(picture: &Bitmap, frames: usize) -> Result<Vec<Bitmap>, Why> {
    if frames == 0 || frames > OWN_MAX_FRAMES {
        return Err(Why::TooManyFrames);
    }
    if !(picture.width as usize).is_multiple_of(frames) {
        return Err(Why::Divides);
    }
    let width = picture.width / frames as u32;
    sized(width, picture.height)?;
    Ok((0..frames as u32).map(|i| picture.cut(i * width, 0, width, picture.height)).collect())
}

fn sized(width: u32, height: u32) -> Result<(), Why> {
    if width > OWN_MAX_SIDE || height > OWN_MAX_SIDE {
        Err(Why::TooBig)
    } else if width < OWN_MIN_SIDE || height < OWN_MIN_SIDE {
        Err(Why::TooSmall)
    } else {
        Ok(())
    }
}

/// Every frame cut to one box that holds them all: the same ground under each, and the middle of the frame still the middle,
/// so a mirrored one stands where the other did. `None` when nothing is drawn in any of them.
pub(super) fn fit(frames: &[Bitmap]) -> Option<(u32, u32, Vec<Bitmap>)> {
    let first = frames.first()?;
    let middle = first.width / 2;
    let (mut half, mut top, mut ground) = (0, first.height, 0);
    let mut any = false;
    for [l, t, r, b] in frames.iter().filter_map(Bitmap::drawn) {
        any = true;
        half = half.max(middle.saturating_sub(l)).max(r.saturating_sub(middle));
        top = top.min(t);
        ground = ground.max(b);
    }
    if !any {
        return None;
    }
    let half = half.clamp(1, middle.max(1));
    let (width, height) = (half * 2, ground - top.min(ground - 1));
    let top = top.min(ground - 1);
    Some((width, height, frames.iter().map(|f| f.cut(middle - half.min(middle), top, width.min(f.width), height)).collect()))
}

/// The frames of a picture the user chose, for `frames` frames when it is a strip (0: as many square ones as fit). A GIF's own
/// frames are used and `frames` is ignored.
pub(super) fn frames_of(bytes: &[u8], frames: usize) -> Result<(Vec<Bitmap>, Info), Why> {
    let kind = safefile::check_image(bytes).map_err(Why::File)?;
    let (w, h) = claimed(bytes).ok_or(Why::Unreadable)?;
    match kind {
        ImageKind::Png => {
            let frames = if frames == 0 { guess_frames(w, h) } else { frames };
            // Looked at before anything is decoded: a strip is at most this wide.
            if frames > OWN_MAX_FRAMES || h > OWN_MAX_SIDE || w > OWN_MAX_SIDE * OWN_MAX_FRAMES as u32 {
                return Err(if frames > OWN_MAX_FRAMES { Why::TooManyFrames } else { Why::TooBig });
            }
            let picture = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).map_err(|_| Why::Unreadable)?.into_rgba8();
            let strip = Bitmap { width: picture.width(), height: picture.height(), pixels: picture.into_raw() };
            Ok((cut_strip(&strip, frames)?, Info { frames, strip: true }))
        }
        ImageKind::Gif => {
            if w > OWN_MAX_SIDE || h > OWN_MAX_SIDE {
                return Err(Why::TooBig);
            }
            sized(w, h)?;
            let decoder = vizamba_core::animcover::gif_frames(bytes).ok_or(Why::Unreadable)?;
            let mut out = Vec::new();
            for frame in decoder.into_frames() {
                if out.len() == OWN_MAX_FRAMES {
                    return Err(Why::TooManyFrames);
                }
                let buffer = frame.map_err(|_| Why::Unreadable)?.into_buffer();
                out.push(Bitmap { width: buffer.width(), height: buffer.height(), pixels: buffer.into_raw() });
            }
            if out.is_empty() {
                return Err(Why::Unreadable);
            }
            let info = Info { frames: out.len(), strip: false };
            Ok((out, info))
        }
        ImageKind::Jpeg | ImageKind::Webp => Err(Why::NotAStrip),
    }
}

/// The pet made of a picture: its frames cut to one box and drawn by the pet's layer. The first cat is not used.
pub fn pet_of(bytes: &[u8], frames: usize) -> Result<(Art, Info), Why> {
    let (cut, info) = frames_of(bytes, frames)?;
    let (width, height, fitted) = fit(&cut).ok_or(Why::Empty)?;
    Ok((Art::single(width, height, fitted), info))
}

static CURRENT: Mutex<Option<&'static Art>> = Mutex::new(None);

/// The loaded pet of the user, if there is one. Each one loaded stays in memory for the run (the user changes it rarely).
pub fn current() -> Option<&'static Art> {
    *CURRENT.lock().unwrap_or_else(|e| e.into_inner())
}

/// Put a picture to use as the user's pet (`None` takes it off).
pub fn set(art: Option<Art>) {
    *CURRENT.lock().unwrap_or_else(|e| e.into_inner()) = art.map(|a| &*Box::leak(Box::new(a)));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture of `w` by `h` with a square of `size` drawn at (`x`, `y`) in each of `n` frames.
    fn strip(n: u32, w: u32, h: u32, x: u32, y: u32, size: u32) -> Bitmap {
        let mut pixels = vec![0u8; (n * w * h * 4) as usize];
        for f in 0..n {
            for j in y..y + size {
                for i in x..x + size {
                    let at = (((j * n * w) + f * w + i) * 4) as usize;
                    pixels[at..at + 4].copy_from_slice(&[9, 9, 9, 255]);
                }
            }
        }
        Bitmap { width: n * w, height: h, pixels }
    }

    fn png(b: &Bitmap) -> Vec<u8> {
        let mut out = Vec::new();
        image::write_buffer_with_format(&mut std::io::Cursor::new(&mut out), &b.pixels, b.width, b.height, image::ColorType::Rgba8, image::ImageFormat::Png).unwrap();
        out
    }

    #[test]
    fn a_strip_is_cut_into_equal_frames() {
        let s = strip(4, 16, 16, 4, 4, 8);
        let frames = cut_strip(&s, 4).unwrap();
        assert_eq!(frames.len(), 4);
        assert!(frames.iter().all(|f| (f.width, f.height) == (16, 16) && f.drawn() == Some([4, 4, 12, 12])));
    }

    #[test]
    fn a_strip_that_does_not_divide_or_has_bad_frames_is_refused() {
        let s = strip(3, 16, 16, 0, 0, 4);
        assert_eq!(cut_strip(&s, 5).err(), Some(Why::Divides));
        assert_eq!(cut_strip(&s, 0).err().unwrap(), Why::TooManyFrames);
        assert_eq!(cut_strip(&s, OWN_MAX_FRAMES + 1).err().unwrap(), Why::TooManyFrames);
        assert_eq!(cut_strip(&strip(1, OWN_MAX_SIDE + 1, 16, 0, 0, 4), 1).err().unwrap(), Why::TooBig);
        assert_eq!(cut_strip(&strip(2, 16, OWN_MAX_SIDE + 1, 0, 0, 4), 2).err().unwrap(), Why::TooBig);
        assert_eq!(cut_strip(&strip(2, OWN_MIN_SIDE - 1, 16, 0, 0, 2), 2).err().unwrap(), Why::TooSmall);
    }

    #[test]
    fn frames_are_guessed_from_a_strip_of_squares() {
        assert_eq!(guess_frames(64, 16), 4);
        assert_eq!(guess_frames(60, 16), 1);
        assert_eq!(guess_frames(16, 16), 1);
        assert_eq!(guess_frames(16 * 100, 16), OWN_MAX_FRAMES);
        assert_eq!(guess_frames(10, 0), 1);
    }

    #[test]
    fn the_frames_are_cut_to_one_box_with_the_middle_kept_in_the_middle() {
        // Two frames: a square far left and one far right of the same frame; the box holds both, symmetric about the middle.
        let b = strip(1, 32, 32, 24, 8, 4);
        let one = strip(1, 32, 32, 2, 10, 4);
        let (w, h, frames) = fit(&[one, b]).unwrap();
        assert_eq!(frames.len(), 2);
        assert!(frames.iter().all(|f| (f.width, f.height) == (w, h)));
        // The middle was 16: the box reaches 14 to the left (the far-left square) and so 14 to the right.
        assert_eq!(w, 28);
        // From the highest drawn row to the lowest ground.
        assert_eq!(h, 14 - 8);
        assert!(frames.iter().all(|f| f.drawn().is_some()));
        assert!(fit(&[Bitmap { width: 8, height: 8, pixels: vec![0; 256] }]).is_none());
    }

    #[test]
    fn a_picture_is_judged_by_what_is_inside_it() {
        let s = strip(3, 16, 16, 4, 4, 8);
        let (frames, info) = frames_of(&png(&s), 3).unwrap();
        assert_eq!((frames.len(), info), (3, Info { frames: 3, strip: true }));
        // Not told, it counts the square frames.
        assert_eq!(frames_of(&png(&s), 0).unwrap().1.frames, 3);
        assert_eq!(frames_of(&png(&s), 5).err().unwrap(), Why::Divides);
        assert_eq!(frames_of(b"not a picture at all", 1).err().unwrap(), Why::File(safefile::Refused::NotAPicture));
        // A JPEG is a picture, but not a strip: it cannot say which frames it has.
        let mut jpeg = Vec::new();
        image::DynamicImage::new_rgb8(16, 16).write_to(&mut std::io::Cursor::new(&mut jpeg), image::ImageFormat::Jpeg).unwrap();
        assert_eq!(frames_of(&jpeg, 1).err().unwrap(), Why::NotAStrip);
    }

    #[test]
    fn a_made_pet_does_one_thing_and_stands_on_one_ground() {
        let s = strip(4, 24, 24, 6, 6, 12);
        let (art, info) = pet_of(&png(&s), 4).unwrap();
        assert_eq!(info.frames, 4);
        let counts = art.counts();
        use super::super::pet_art::Anim;
        assert_eq!(counts[Anim::Walk as usize], 4);
        assert_eq!(counts[Anim::Run as usize], 4);
        assert_eq!(counts[Anim::Call as usize], 4);
        for anim in [Anim::Idle, Anim::Sit, Anim::Sleep, Anim::Lie, Anim::Stretch] {
            assert_eq!(counts[anim as usize], 1);
        }
        assert!(art.frame(Anim::Walk, 3, true).is_some() && art.frame(Anim::Walk, 4, false).is_none());
        assert_eq!((art.width, art.height), (12, 12));
    }

    #[test]
    fn a_gif_gives_its_own_frames() {
        let mut out = Vec::new();
        {
            let mut enc = image::codecs::gif::GifEncoder::new(&mut out);
            for i in 0..3u8 {
                let mut img = image::RgbaImage::new(16, 16);
                for x in 0..(4 + i as u32) {
                    img.put_pixel(x, 8, image::Rgba([200, 10, 10, 255]));
                }
                enc.encode_frame(image::Frame::new(img)).unwrap();
            }
        }
        // The frame count asked for is ignored: a GIF has its own.
        let (frames, info) = frames_of(&out, 7).unwrap();
        assert_eq!((frames.len(), info), (3, Info { frames: 3, strip: false }));
        assert!(frames.iter().all(|f| (f.width, f.height) == (16, 16)));
        let (art, _) = pet_of(&out, 0).unwrap();
        assert_eq!(art.counts()[1], 3);
    }

    #[test]
    fn an_empty_picture_is_no_pet() {
        let blank = Bitmap { width: 32, height: 16, pixels: vec![0; 32 * 16 * 4] };
        assert_eq!(pet_of(&png(&blank), 2).err(), Some(Why::Empty));
    }
}
