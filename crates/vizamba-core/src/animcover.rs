use crate::safefile;
use image::{AnimationDecoder, ImageDecoder};

/// The most bytes an animated cover may have (the picture limit of `safefile`).
pub const MAX_BYTES: u64 = safefile::MAX_IMAGE_BYTES;
/// The most frames a file may hold; one with more stays still.
pub const MAX_SOURCE_FRAMES: usize = 240;
/// The largest a frame of the file may be, in a side and in pixels: decoding is the work, so it is judged before it starts.
pub const MAX_SOURCE_SIDE: u32 = 2048;
pub const MAX_SOURCE_PIXELS: u64 = 4 * 1024 * 1024;
/// What is kept for showing: at most this many frames, each at most this many pixels a side, and never more than
/// `MAX_TOTAL_PIXELS` in all (32 MB of RGBA).
pub const MAX_KEPT_FRAMES: usize = 48;
pub const MAX_FRAME_SIDE: u32 = 512;
pub const MAX_TOTAL_PIXELS: u64 = 8_000_000;
/// A frame is never shown for less than this; a file that says less (or nothing) gets `DEFAULT_DELAY_MS`, as browsers do.
pub const MIN_DELAY_MS: u32 = 20;
pub const DEFAULT_DELAY_MS: u32 = 100;
/// How many bytes from the start of a file tell whether it could be animated (see [`could_be_animated`]).
pub const PROBE_BYTES: usize = 32;

/// The two kinds that can move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Gif,
    Webp,
}

/// Why a file is not shown moving. Every one of them leaves the ordinary still cover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// Not a GIF or WebP, or one with a single frame.
    NotAnimated,
    /// More than `MAX_BYTES`.
    TooLarge,
    /// More than `MAX_SOURCE_FRAMES` frames.
    TooManyFrames,
    /// A frame larger than `MAX_SOURCE_SIDE` or `MAX_SOURCE_PIXELS`.
    TooManyPixels,
    /// The container is damaged or the decoder could not read it.
    Unreadable,
}

/// What a file says about itself, read from its container: its size and the delay of every frame in milliseconds (as written).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scan {
    pub kind: Kind,
    pub width: u32,
    pub height: u32,
    pub delays_ms: Vec<u32>,
}

impl Scan {
    pub fn frames(&self) -> usize {
        self.delays_ms.len()
    }
}

fn le16(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(*b.get(at)?) | u32::from(*b.get(at + 1)?) << 8)
}

fn le24(b: &[u8], at: usize) -> Option<u32> {
    Some(le16(b, at)? | u32::from(*b.get(at + 2)?) << 16)
}

fn le32(b: &[u8], at: usize) -> Option<u32> {
    Some(le24(b, at)? | u32::from(*b.get(at + 3)?) << 24)
}

/// Whether the first bytes of a file could be an animated one: a GIF (only its whole body says how many frames it has) or a
/// WebP whose header says it is animated. A server that is asked for a cover is read this far first, so a still JPEG, PNG or
/// WebP costs a few bytes and not the whole picture.
pub fn could_be_animated(head: &[u8]) -> bool {
    match safefile::image_kind(head) {
        Some(safefile::ImageKind::Gif) => true,
        Some(safefile::ImageKind::Webp) => webp_animated_flag(head),
        _ => false,
    }
}

/// The animation flag of a WebP's extended header (`VP8X`), if it has one in `head`.
fn webp_animated_flag(head: &[u8]) -> bool {
    head.len() >= 21 && &head[12..16] == b"VP8X" && head[20] & 0x02 != 0
}

/// Read a file's frames and sizes from its container. `None` when it is not a GIF or WebP, or the container is damaged.
/// Nothing is decoded; at most `MAX_SOURCE_FRAMES + 1` frames are counted, so a file with a million of them is judged at once.
pub fn scan(bytes: &[u8]) -> Option<Scan> {
    match safefile::image_kind(bytes)? {
        safefile::ImageKind::Gif => scan_gif(bytes),
        safefile::ImageKind::Webp => scan_webp(bytes),
        _ => None,
    }
}

fn scan_gif(b: &[u8]) -> Option<Scan> {
    let (width, height) = (le16(b, 6)?, le16(b, 8)?);
    let packed = *b.get(10)?;
    let mut at = 13 + if packed & 0x80 != 0 { 3 << ((packed & 7) + 1) } else { 0 };
    let mut delays = Vec::new();
    // The delay of the next picture, from the control block that comes before it.
    let mut next_delay = 0u32;
    loop {
        match *b.get(at)? {
            // A picture: its descriptor, an optional colour table, the code size and the data in sub-blocks.
            0x2C => {
                let local = *b.get(at + 9)?;
                at += 10 + if local & 0x80 != 0 { 3 << ((local & 7) + 1) } else { 0 } + 1;
                at = skip_sub_blocks(b, at)?;
                delays.push(next_delay * 10);
                next_delay = 0;
                if delays.len() > MAX_SOURCE_FRAMES {
                    break;
                }
            }
            // An extension: the graphic control block (0xF9) carries the delay in hundredths of a second.
            0x21 => {
                if *b.get(at + 1)? == 0xF9 && *b.get(at + 2)? >= 4 {
                    next_delay = le16(b, at + 4)?;
                }
                at = skip_sub_blocks(b, at + 2)?;
            }
            0x3B => break,
            _ => return None,
        }
    }
    Some(Scan { kind: Kind::Gif, width, height, delays_ms: delays })
}

/// The position after a run of sub-blocks (a length byte and that many bytes, ended by a zero length) that starts at `at`.
fn skip_sub_blocks(b: &[u8], mut at: usize) -> Option<usize> {
    loop {
        let n = usize::from(*b.get(at)?);
        at += 1 + n;
        if n == 0 {
            return Some(at);
        }
    }
}

fn scan_webp(b: &[u8]) -> Option<Scan> {
    let (mut width, mut height) = (0, 0);
    let mut animated = false;
    let mut delays = Vec::new();
    let mut at = 12;
    while at + 8 <= b.len() {
        let (tag, size) = (&b[at..at + 4], le32(b, at + 4)? as usize);
        let body = at + 8;
        match tag {
            b"VP8X" => {
                animated = *b.get(body)? & 0x02 != 0;
                width = le24(b, body + 4)? + 1;
                height = le24(b, body + 7)? + 1;
            }
            // A frame of an animation: its offset, size and, in three bytes, how long it shows (milliseconds).
            b"ANMF" => {
                delays.push(le24(b, body + 12)?);
                if delays.len() > MAX_SOURCE_FRAMES {
                    break;
                }
            }
            // A still picture's own header, for the size when there is no extended one.
            b"VP8 " if width == 0 => {
                width = le16(b, body + 6)? & 0x3FFF;
                height = le16(b, body + 8)? & 0x3FFF;
            }
            b"VP8L" if width == 0 => {
                let bits = le32(b, body + 1)?;
                width = (bits & 0x3FFF) + 1;
                height = ((bits >> 14) & 0x3FFF) + 1;
            }
            _ => {}
        }
        // Chunks are padded to an even length.
        at = body.checked_add(size)?.checked_add(size & 1)?;
    }
    if !animated {
        delays.clear();
    }
    Some(Scan { kind: Kind::Webp, width, height, delays_ms: delays })
}

/// Judge a file already in memory: is it animated, and within the limits? The limits come before any decoding.
pub fn judge(len: u64, scan: &Scan) -> Result<(), Refused> {
    if len > MAX_BYTES {
        return Err(Refused::TooLarge);
    }
    if scan.frames() < 2 {
        return Err(Refused::NotAnimated);
    }
    if scan.frames() > MAX_SOURCE_FRAMES {
        return Err(Refused::TooManyFrames);
    }
    if scan.width == 0 || scan.height == 0 || scan.width > MAX_SOURCE_SIDE || scan.height > MAX_SOURCE_SIDE || u64::from(scan.width) * u64::from(scan.height) > MAX_SOURCE_PIXELS {
        return Err(Refused::TooManyPixels);
    }
    Ok(())
}

/// The size frames are kept at: the file's own, shrunk (keeping its shape) so that neither side passes `MAX_FRAME_SIDE`.
pub fn frame_size(width: u32, height: u32) -> (u32, u32) {
    let longest = width.max(height).max(1);
    if longest <= MAX_FRAME_SIDE {
        return (width.max(1), height.max(1));
    }
    let scale = |side: u32| ((u64::from(side) * u64::from(MAX_FRAME_SIDE) + u64::from(longest) / 2) / u64::from(longest)).max(1) as u32;
    (scale(width), scale(height))
}

/// How many frames are kept of a picture of this size: `MAX_KEPT_FRAMES`, fewer where they would pass `MAX_TOTAL_PIXELS`, never fewer than two.
pub fn frame_budget(width: u32, height: u32) -> usize {
    let each = (u64::from(width.max(1)) * u64::from(height.max(1))).max(1);
    ((MAX_TOTAL_PIXELS / each) as usize).clamp(2, MAX_KEPT_FRAMES)
}

/// A delay as it is shown: nothing or a hundredth of a second (what a GIF writes for "as fast as possible") is
/// `DEFAULT_DELAY_MS`; anything else at least `MIN_DELAY_MS`.
pub fn shown_delay(written_ms: u32) -> u32 {
    if written_ms <= 10 {
        DEFAULT_DELAY_MS
    } else {
        written_ms.max(MIN_DELAY_MS)
    }
}

/// One frame that is kept: which frame of the file it is and how long it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pick {
    pub index: usize,
    pub delay_ms: u32,
}

/// Which frames to keep, at most `keep`: all of them when there are no more than that, else evenly spread ones. A kept frame
/// shows for its own time and that of the frames dropped after it, so the loop takes as long as it did.
pub fn select_frames(written_delays_ms: &[u32], keep: usize) -> Vec<Pick> {
    let n = written_delays_ms.len();
    let keep = keep.max(1);
    let delay = |i: usize| shown_delay(written_delays_ms[i]);
    if n <= keep {
        return (0..n).map(|index| Pick { index, delay_ms: delay(index) }).collect();
    }
    let start = |k: usize| k * n / keep;
    (0..keep)
        .map(|k| {
            let (from, to) = (start(k), if k + 1 == keep { n } else { start(k + 1) });
            Pick { index: from, delay_ms: (from..to).map(delay).sum() }
        })
        .collect()
}

/// Which of the shown frames is on screen `elapsed_ms` after the animation started; it loops.
pub fn frame_at(delays_ms: &[u32], elapsed_ms: u64) -> usize {
    let total: u64 = delays_ms.iter().map(|d| u64::from(*d)).sum();
    if total == 0 {
        return 0;
    }
    let mut t = elapsed_ms % total;
    for (i, d) in delays_ms.iter().enumerate() {
        if t < u64::from(*d) {
            return i;
        }
        t -= u64::from(*d);
    }
    0
}

/// How long until the frame on screen changes, so a screen asks to be drawn when it must and not before.
pub fn until_next_frame(delays_ms: &[u32], elapsed_ms: u64) -> u64 {
    let total: u64 = delays_ms.iter().map(|d| u64::from(*d)).sum();
    if total == 0 {
        return u64::MAX;
    }
    let mut t = elapsed_ms % total;
    for d in delays_ms {
        if t < u64::from(*d) {
            return u64::from(*d) - t;
        }
        t -= u64::from(*d);
    }
    u64::MAX
}

/// One kept frame: RGBA pixels, `width * height * 4` of them.
#[derive(Debug, Clone)]
pub struct Frame {
    pub rgba: Vec<u8>,
    pub delay_ms: u32,
}

/// An animated cover ready to show: every frame the same size.
#[derive(Debug, Clone)]
pub struct Animation {
    pub width: u32,
    pub height: u32,
    pub frames: Vec<Frame>,
}

impl Animation {
    pub fn delays_ms(&self) -> Vec<u32> {
        self.frames.iter().map(|f| f.delay_ms).collect()
    }

    /// Bytes of pixels held, which never passes `MAX_TOTAL_PIXELS * 4`.
    pub fn bytes(&self) -> usize {
        self.frames.iter().map(|f| f.rgba.len()).sum()
    }
}

/// The frames of a GIF, read with a limit on memory: each one says its own size, which need not be the picture's, and the
/// decoder makes room for what it says before it reads it (65535 a side is 17 GB, which would end the program).
pub fn gif_frames(bytes: &[u8]) -> Option<image::codecs::gif::GifDecoder<std::io::Cursor<&[u8]>>> {
    let mut decoder = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes)).ok()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_SOURCE_PIXELS * 4 * 4);
    decoder.set_limits(limits).ok()?;
    Some(decoder)
}

/// Judge and decode an animated cover. A still picture, a file over a limit or a damaged one is refused and the caller keeps
/// the still cover it has. Only the frames that are kept are shrunk and held, one at a time, so the work is bounded by the
/// limits above.
pub fn decode(bytes: &[u8]) -> Result<Animation, Refused> {
    let info = scan(bytes).ok_or(Refused::NotAnimated)?;
    judge(bytes.len() as u64, &info)?;
    let (width, height) = frame_size(info.width, info.height);
    let picks = select_frames(&info.delays_ms, frame_budget(width, height));
    let frames = match info.kind {
        Kind::Gif => {
            let decoder = gif_frames(bytes).ok_or(Refused::Unreadable)?;
            collect(decoder, &picks, width, height)?
        }
        Kind::Webp => {
            let decoder = image::codecs::webp::WebPDecoder::new(std::io::Cursor::new(bytes)).map_err(|_| Refused::Unreadable)?;
            collect(decoder, &picks, width, height)?
        }
    };
    if frames.len() < 2 {
        return Err(Refused::NotAnimated);
    }
    Ok(Animation { width, height, frames })
}

fn collect<'a>(decoder: impl AnimationDecoder<'a> + ImageDecoder, picks: &[Pick], width: u32, height: u32) -> Result<Vec<Frame>, Refused> {
    let mut wanted = picks.iter().peekable();
    let mut out = Vec::with_capacity(picks.len());
    for (index, frame) in decoder.into_frames().enumerate() {
        let Some(pick) = wanted.peek() else { break };
        if pick.index != index {
            // Not kept: the decoder still has to walk through it (frames build on each other), but it is dropped at once.
            continue;
        }
        let frame = frame.map_err(|_| Refused::Unreadable)?;
        let buffer = frame.into_buffer();
        let buffer = if buffer.dimensions() == (width, height) { buffer } else { image::imageops::resize(&buffer, width, height, image::imageops::FilterType::Triangle) };
        out.push(Frame { rgba: buffer.into_raw(), delay_ms: pick.delay_ms });
        wanted.next();
    }
    Ok(out)
}

/// The names a cover that moves has next to music files, in the order they are looked for.
pub const LOCAL_NAMES: [&str; 2] = ["cover.webp", "cover.gif"];

/// An animated cover next to music files (`cover.webp`, `cover.gif`), if the folder has one that is an ordinary file inside it
/// (a link out of the folder is refused) and within the limits: its place and its bytes. Only its container is read here; the
/// picture is decoded when it is shown.
pub fn find_local(dir: &std::path::Path) -> Option<(std::path::PathBuf, Vec<u8>)> {
    LOCAL_NAMES.iter().filter_map(|name| safefile::inside(dir, name)).find_map(|path| {
        let bytes = safefile::read_image_in(dir, &path).ok()?;
        judge(bytes.len() as u64, &scan(&bytes)?).ok()?;
        Some((path, bytes))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{codecs::gif::GifEncoder, Delay, Frame as ImageFrame, Rgba, RgbaImage};

    fn solid(w: u32, h: u32, shade: u8) -> RgbaImage {
        RgbaImage::from_pixel(w, h, Rgba([shade, 255 - shade, 128, 255]))
    }

    /// An animated GIF of `n` frames, each `delay_ms` long.
    fn gif(w: u32, h: u32, n: u32, delay_ms: u32) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut encoder = GifEncoder::new(&mut out);
            for i in 0..n {
                let frame = ImageFrame::from_parts(solid(w, h, (i * 7 % 250) as u8), 0, 0, Delay::from_numer_denom_ms(delay_ms, 1));
                encoder.encode_frame(frame).unwrap();
            }
        }
        out
    }

    #[test]
    fn a_gif_frame_larger_than_its_picture_is_refused_before_it_is_decoded() {
        let mut bytes = gif(16, 12, 3, 80);
        // The first picture's own size, which nothing held to the 16 x 12 of the file: 17 GB when it is decoded.
        let at = bytes.windows(5).position(|w| w == [0x2C, 0, 0, 0, 0]).unwrap();
        bytes[at + 5..at + 9].copy_from_slice(&[0xFF; 4]);
        assert_eq!(decode(&bytes).err(), Some(Refused::Unreadable));
    }

    /// A WebP of `n` lossless frames wrapped as an animation (the encoder of the image crate makes stills only).
    fn webp(w: u32, h: u32, n: u32, delay_ms: u32) -> Vec<u8> {
        let mut body = Vec::new();
        for i in 0..n {
            let mut still = Vec::new();
            image::codecs::webp::WebPEncoder::new_lossless(&mut still).write_image(solid(w, h, (i * 7 % 250) as u8).as_raw(), w, h, image::ExtendedColorType::Rgba8).unwrap();
            // The still is RIFF, size, WEBP and then its picture chunk; the animation holds that chunk inside a frame chunk.
            let chunk = &still[12..];
            let mut frame = vec![0, 0, 0, 0, 0, 0];
            frame.extend_from_slice(&(w - 1).to_le_bytes()[..3]);
            frame.extend_from_slice(&(h - 1).to_le_bytes()[..3]);
            frame.extend_from_slice(&delay_ms.to_le_bytes()[..3]);
            frame.push(0);
            frame.extend_from_slice(chunk);
            body.extend_from_slice(b"ANMF");
            body.extend_from_slice(&(frame.len() as u32).to_le_bytes());
            body.extend_from_slice(&frame);
            if frame.len() % 2 == 1 {
                body.push(0);
            }
        }
        let mut header = Vec::new();
        header.extend_from_slice(b"VP8X");
        header.extend_from_slice(&10u32.to_le_bytes());
        header.push(0x02);
        header.extend_from_slice(&[0, 0, 0]);
        header.extend_from_slice(&(w - 1).to_le_bytes()[..3]);
        header.extend_from_slice(&(h - 1).to_le_bytes()[..3]);
        let mut anim = Vec::new();
        anim.extend_from_slice(b"ANIM");
        anim.extend_from_slice(&6u32.to_le_bytes());
        anim.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
        let mut out = b"RIFF".to_vec();
        out.extend_from_slice(&((4 + header.len() + anim.len() + body.len()) as u32).to_le_bytes());
        out.extend_from_slice(b"WEBP");
        out.extend_from_slice(&header);
        out.extend_from_slice(&anim);
        out.extend_from_slice(&body);
        out
    }

    use image::ImageEncoder;

    #[test]
    fn a_gif_is_read_from_its_container() {
        let bytes = gif(16, 12, 5, 80);
        let info = scan(&bytes).unwrap();
        assert_eq!((info.kind, info.width, info.height, info.frames()), (Kind::Gif, 16, 12, 5));
        assert!(info.delays_ms.iter().all(|d| *d == 80));
        assert!(could_be_animated(&bytes));
        assert_eq!(judge(bytes.len() as u64, &info), Ok(()));
    }

    #[test]
    fn a_webp_is_read_from_its_container() {
        let bytes = webp(20, 10, 4, 120);
        let info = scan(&bytes).unwrap();
        assert_eq!((info.kind, info.width, info.height, info.frames()), (Kind::Webp, 20, 10, 4));
        assert_eq!(info.delays_ms, vec![120; 4]);
        assert!(could_be_animated(&bytes[..PROBE_BYTES]), "the first bytes are enough for a WebP");
    }

    #[test]
    fn a_still_picture_is_not_animated() {
        let mut still = Vec::new();
        image::codecs::webp::WebPEncoder::new_lossless(&mut still).write_image(solid(8, 8, 1).as_raw(), 8, 8, image::ExtendedColorType::Rgba8).unwrap();
        assert!(!could_be_animated(&still[..PROBE_BYTES.min(still.len())]));
        let info = scan(&still).unwrap();
        assert_eq!(info.frames(), 0);
        assert_eq!(judge(still.len() as u64, &info), Err(Refused::NotAnimated));
        assert_eq!(decode(&still).err(), Some(Refused::NotAnimated));
        // A one-frame GIF is a still too, and PNG and JPEG never are.
        let one = gif(8, 8, 1, 50);
        assert_eq!(decode(&one).err(), Some(Refused::NotAnimated));
        assert!(!could_be_animated(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0]));
        assert!(!could_be_animated(&[0xFF, 0xD8, 0xFF, 0xE0]));
        assert!(scan(b"not a picture at all").is_none());
    }

    #[test]
    fn damaged_files_are_refused_without_a_panic() {
        let bytes = gif(8, 8, 3, 50);
        for cut in [7, 12, 20, bytes.len() / 2, bytes.len() - 1] {
            // Whatever is left of it, it is judged and never panics.
            let _ = scan(&bytes[..cut]);
            let _ = decode(&bytes[..cut]);
        }
        let bytes = webp(8, 8, 3, 50);
        for cut in [12, 16, 24, 40, bytes.len() / 2] {
            let _ = scan(&bytes[..cut]);
            let _ = decode(&bytes[..cut]);
        }
    }

    #[test]
    fn limits_are_judged_before_anything_is_decoded() {
        let info = |w, h, n: usize| Scan { kind: Kind::Gif, width: w, height: h, delays_ms: vec![50; n] };
        assert_eq!(judge(1000, &info(500, 500, 10)), Ok(()));
        assert_eq!(judge(MAX_BYTES + 1, &info(500, 500, 10)), Err(Refused::TooLarge));
        assert_eq!(judge(MAX_BYTES, &info(500, 500, 10)), Ok(()));
        assert_eq!(judge(1000, &info(500, 500, 1)), Err(Refused::NotAnimated));
        assert_eq!(judge(1000, &info(500, 500, MAX_SOURCE_FRAMES)), Ok(()));
        assert_eq!(judge(1000, &info(500, 500, MAX_SOURCE_FRAMES + 1)), Err(Refused::TooManyFrames));
        assert_eq!(judge(1000, &info(MAX_SOURCE_SIDE + 1, 100, 10)), Err(Refused::TooManyPixels));
        assert_eq!(judge(1000, &info(2048, 2048, 10)), Ok(()), "4 194 304 pixels is the most, and 2048 x 2048 is exactly that");
        assert_eq!(judge(1000, &info(2048, 2049, 10)), Err(Refused::TooManyPixels));
        assert_eq!(judge(1000, &info(2000, 2000, 10)), Ok(()));
        assert_eq!(judge(1000, &info(2047, 2047, 10)), Ok(()));
        assert_eq!(judge(1000, &info(1500, 2800, 10)), Err(Refused::TooManyPixels));
        assert_eq!(judge(1000, &info(0, 500, 10)), Err(Refused::TooManyPixels));
    }

    #[test]
    fn a_file_with_far_too_many_frames_is_stopped_while_it_is_counted() {
        let many = gif(2, 2, (MAX_SOURCE_FRAMES + 20) as u32, 10);
        let info = scan(&many).unwrap();
        assert!(info.frames() > MAX_SOURCE_FRAMES && info.frames() <= MAX_SOURCE_FRAMES + 1, "counting stops one past the limit, got {}", info.frames());
        assert_eq!(judge(many.len() as u64, &info), Err(Refused::TooManyFrames));
        assert_eq!(decode(&many).err(), Some(Refused::TooManyFrames));
    }

    #[test]
    fn frames_are_shrunk_and_budgeted_by_pixels() {
        assert_eq!(frame_size(300, 200), (300, 200));
        assert_eq!(frame_size(1024, 512), (512, 256));
        assert_eq!(frame_size(400, 2000), (102, 512));
        assert_eq!(frame_size(1, 1), (1, 1));
        assert_eq!(frame_budget(512, 512), 30, "8 000 000 / 262 144");
        assert_eq!(frame_budget(100, 100), MAX_KEPT_FRAMES);
        assert_eq!(frame_budget(2048, 2048), 2, "never fewer than two");
        // The most that is ever held.
        for (w, h) in [(512, 512), (512, 100), (100, 100), (2048, 2047)] {
            let (fw, fh) = frame_size(w, h);
            assert!(frame_budget(fw, fh) as u64 * u64::from(fw) * u64::from(fh) <= MAX_TOTAL_PIXELS.max(2 * u64::from(fw) * u64::from(fh)));
        }
    }

    #[test]
    fn delays_are_what_browsers_show() {
        assert_eq!(shown_delay(0), DEFAULT_DELAY_MS);
        assert_eq!(shown_delay(10), DEFAULT_DELAY_MS);
        assert_eq!(shown_delay(11), MIN_DELAY_MS);
        assert_eq!(shown_delay(20), 20);
        assert_eq!(shown_delay(250), 250);
    }

    #[test]
    fn all_frames_are_kept_when_there_are_few() {
        let picks = select_frames(&[50, 0, 70], 48);
        assert_eq!(picks, vec![Pick { index: 0, delay_ms: 50 }, Pick { index: 1, delay_ms: 100 }, Pick { index: 2, delay_ms: 70 }]);
        assert!(select_frames(&[], 10).is_empty());
    }

    #[test]
    fn too_many_frames_are_spread_and_the_loop_keeps_its_length() {
        let delays: Vec<u32> = (0..100).map(|i| 30 + i % 7 * 10).collect();
        let picks = select_frames(&delays, 24);
        assert_eq!(picks.len(), 24);
        assert_eq!(picks[0].index, 0);
        assert!(picks.windows(2).all(|w| w[0].index < w[1].index), "in order, none twice");
        assert!(picks.last().unwrap().index < 100);
        let before: u32 = delays.iter().map(|d| shown_delay(*d)).sum();
        let after: u32 = picks.iter().map(|p| p.delay_ms).sum();
        assert_eq!(before, after, "the loop takes as long as it did");
        // Evenly: no kept frame is more than one step further on than the one before.
        assert!(picks.windows(2).all(|w| w[1].index - w[0].index <= 100 / 24 + 1));
        assert_eq!(select_frames(&delays, 1).len(), 1);
        assert_eq!(select_frames(&delays, 0).len(), 1, "never asked for none");
    }

    #[test]
    fn the_frame_on_screen_follows_the_clock_and_loops() {
        let d = [100, 200, 100];
        assert_eq!(frame_at(&d, 0), 0);
        assert_eq!(frame_at(&d, 99), 0);
        assert_eq!(frame_at(&d, 100), 1);
        assert_eq!(frame_at(&d, 299), 1);
        assert_eq!(frame_at(&d, 300), 2);
        assert_eq!(frame_at(&d, 400), 0, "it loops");
        assert_eq!(frame_at(&d, 4_000_000_100), 1);
        assert_eq!(frame_at(&[], 5), 0);
        assert_eq!(until_next_frame(&d, 0), 100);
        assert_eq!(until_next_frame(&d, 150), 150);
        assert_eq!(until_next_frame(&d, 399), 1);
        assert_eq!(until_next_frame(&[], 5), u64::MAX);
    }

    #[test]
    fn a_gif_decodes_to_the_kept_frames() {
        let bytes = gif(16, 12, 5, 80);
        let anim = decode(&bytes).unwrap();
        assert_eq!((anim.width, anim.height, anim.frames.len()), (16, 12, 5));
        assert!(anim.frames.iter().all(|f| f.rgba.len() == 16 * 12 * 4 && f.delay_ms == 80));
        assert_ne!(anim.frames[0].rgba, anim.frames[1].rgba, "the frames differ");
    }

    #[test]
    fn a_webp_decodes_to_the_kept_frames() {
        let bytes = webp(24, 16, 6, 60);
        let anim = decode(&bytes).unwrap();
        assert_eq!((anim.width, anim.height, anim.frames.len()), (24, 16, 6));
        assert!(anim.frames.iter().all(|f| f.rgba.len() == 24 * 16 * 4 && f.delay_ms == 60));
        assert_ne!(anim.frames[0].rgba, anim.frames[3].rgba);
    }

    #[test]
    fn a_big_animation_is_shrunk_and_thinned_within_the_budget() {
        let bytes = gif(800, 600, 60, 40);
        let anim = decode(&bytes).unwrap();
        assert_eq!((anim.width, anim.height), (512, 384));
        assert_eq!(anim.frames.len(), frame_budget(512, 384));
        assert!(anim.frames.len() < 60);
        assert!(anim.bytes() as u64 <= MAX_TOTAL_PIXELS * 4);
        assert_eq!(anim.frames.iter().map(|f| f.delay_ms).sum::<u32>(), 60 * 40, "the loop is as long as the file's");
    }

    #[test]
    fn lists_show_the_first_frame_and_never_decode_the_rest() {
        // The still path every list uses takes the first frame of a moving picture.
        let first = crate::pictures::decode_limited(&gif(10, 6, 4, 50)).expect("a GIF shows its first frame");
        assert_eq!((first.width(), first.height()), (10, 6));
        let first = crate::pictures::decode_limited(&webp(10, 6, 4, 50)).expect("an animated WebP shows its first frame");
        assert_eq!((first.width(), first.height()), (10, 6));
    }

    #[test]
    fn a_cover_next_to_music_files_is_found_by_name_and_judged() {
        let dir = std::env::temp_dir().join(format!("vizamba-animcover-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(find_local(&dir).is_none(), "an empty folder has none");
        // A file called cover.gif that is not a picture is not taken.
        std::fs::write(dir.join("cover.gif"), b"this is not a picture").unwrap();
        assert!(find_local(&dir).is_none());
        // A still one is not animated.
        std::fs::write(dir.join("cover.gif"), gif(8, 8, 1, 50)).unwrap();
        assert!(find_local(&dir).is_none());
        std::fs::write(dir.join("cover.gif"), gif(8, 8, 3, 50)).unwrap();
        assert_eq!(find_local(&dir).map(|f| f.0), Some(dir.join("cover.gif")));
        // cover.webp comes first when both are there.
        std::fs::write(dir.join("cover.webp"), webp(8, 8, 3, 50)).unwrap();
        assert_eq!(find_local(&dir).map(|f| f.0), Some(dir.join("cover.webp")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
