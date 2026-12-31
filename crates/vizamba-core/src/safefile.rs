use std::io::Read;
use std::path::{Path, PathBuf};

/// The most bytes a picture file may have, and the most pixels it may decode to (so a small file that claims a huge picture
/// is refused before anything is decoded).
pub const MAX_IMAGE_BYTES: u64 = 10 * 1024 * 1024;
pub const MAX_IMAGE_SIDE: u32 = 8192;
pub const MAX_IMAGE_PIXELS: u64 = 48_000_000;

/// Why a file was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// It could not be opened or read.
    Unreadable,
    /// It is not an ordinary file (a folder, a device, a pipe) or it is a link that leaves the folder it was found in.
    NotAFile,
    /// It is larger than `MAX_IMAGE_BYTES`.
    TooLarge,
    /// Inside it is not a PNG, JPEG, GIF or WebP picture (whatever its name says).
    NotAPicture,
    /// The picture claims more than `MAX_IMAGE_SIDE` a side or `MAX_IMAGE_PIXELS` in all.
    TooManyPixels,
    /// Inside it is not a music file of a supported kind.
    NotMusic,
}

/// The kinds of picture that are taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    Png,
    Jpeg,
    Gif,
    Webp,
}

/// What a picture is by its first bytes.
pub fn image_kind(head: &[u8]) -> Option<ImageKind> {
    if head.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some(ImageKind::Png)
    } else if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(ImageKind::Jpeg)
    } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        Some(ImageKind::Gif)
    } else if head.len() >= 12 && &head[..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        Some(ImageKind::Webp)
    } else {
        None
    }
}

/// Whether the first bytes are those of a music file of a kind the program plays: FLAC, MP3 or MP2 (a tag or a frame), Ogg
/// (Vorbis, Opus), MP4 / M4A, ADTS AAC, WAV, Matroska / WebM, AIFF or CAF.
pub fn is_music(head: &[u8]) -> bool {
    let h = head;
    h.starts_with(b"fLaC")
        || h.starts_with(b"ID3")
        || h.starts_with(b"OggS")
        || (h.len() >= 2 && h[0] == 0xFF && h[1] & 0xE0 == 0xE0) // an MPEG audio or ADTS frame
        || (h.len() >= 12 && &h[4..8] == b"ftyp")
        || (h.len() >= 12 && &h[..4] == b"RIFF" && &h[8..12] == b"WAVE")
        || h.starts_with(&[0x1A, 0x45, 0xDF, 0xA3])
        || (h.len() >= 12 && &h[..4] == b"FORM" && (&h[8..12] == b"AIFF" || &h[8..12] == b"AIFC"))
        || h.starts_with(b"caff")
}

/// Whether the file at `path` starts like a music file. It must be an ordinary file; a link is not followed.
pub fn looks_like_music(path: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else { return false };
    if !meta.file_type().is_file() {
        return false;
    }
    let mut head = [0u8; 12];
    let Ok(mut f) = std::fs::File::open(path) else { return false };
    let n = f.read(&mut head).unwrap_or(0);
    is_music(&head[..n])
}

/// The pixels a picture claims, read from its header without decoding it.
fn claimed_size(bytes: &[u8]) -> Option<(u32, u32)> {
    // A PNG says it in its first chunk (the decoder itself may refuse a huge one, which would hide why).
    if image_kind(bytes) == Some(ImageKind::Png) && bytes.len() >= 24 && &bytes[12..16] == b"IHDR" {
        return Some((u32::from_be_bytes(bytes[16..20].try_into().ok()?), u32::from_be_bytes(bytes[20..24].try_into().ok()?)));
    }
    image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?.into_dimensions().ok()
}

/// Judge a picture that is already in memory: its signature, then the size it claims.
pub fn check_image(bytes: &[u8]) -> Result<ImageKind, Refused> {
    let kind = image_kind(bytes).ok_or(Refused::NotAPicture)?;
    let (w, h) = claimed_size(bytes).ok_or(Refused::NotAPicture)?;
    if w == 0 || h == 0 || w > MAX_IMAGE_SIDE || h > MAX_IMAGE_SIDE || u64::from(w) * u64::from(h) > MAX_IMAGE_PIXELS {
        return Err(Refused::TooManyPixels);
    }
    Ok(kind)
}

/// Read a picture the user chose: an ordinary file (a link the user picked is followed to its target, which must itself be an
/// ordinary file), at most `MAX_IMAGE_BYTES`, with a picture's signature and a sane size. Nothing is decoded.
pub fn read_image(path: &Path) -> Result<Vec<u8>, Refused> {
    let real = std::fs::canonicalize(path).map_err(|_| Refused::Unreadable)?;
    read_image_at(&real)
}

/// The same for a picture found inside a folder (a cover next to the songs): a link is refused, and so is anything that is
/// not inside `root`.
pub fn read_image_in(root: &Path, path: &Path) -> Result<Vec<u8>, Refused> {
    let meta = std::fs::symlink_metadata(path).map_err(|_| Refused::Unreadable)?;
    if meta.file_type().is_symlink() {
        return Err(Refused::NotAFile);
    }
    let (root, real) = (std::fs::canonicalize(root).map_err(|_| Refused::Unreadable)?, std::fs::canonicalize(path).map_err(|_| Refused::Unreadable)?);
    if !real.starts_with(&root) {
        return Err(Refused::NotAFile);
    }
    read_image_at(&real)
}

fn read_image_at(real: &Path) -> Result<Vec<u8>, Refused> {
    // Asked before opening: Windows cannot open a folder at all, and opening a pipe would wait for someone to write.
    if std::fs::metadata(real).is_ok_and(|m| !m.is_file()) {
        return Err(Refused::NotAFile);
    }
    let file = std::fs::File::open(real).map_err(|_| Refused::Unreadable)?;
    // Looked at on the open file, so it cannot be swapped for something else in between.
    let meta = file.metadata().map_err(|_| Refused::Unreadable)?;
    if !meta.is_file() {
        return Err(Refused::NotAFile);
    }
    if meta.len() > MAX_IMAGE_BYTES {
        return Err(Refused::TooLarge);
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    // One byte more than allowed, so a file that grew meanwhile is still caught.
    file.take(MAX_IMAGE_BYTES + 1).read_to_end(&mut bytes).map_err(|_| Refused::Unreadable)?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err(Refused::TooLarge);
    }
    check_image(&bytes)?;
    Ok(bytes)
}

/// Whether `path` lies inside `root` once links are resolved.
pub fn is_inside(root: &Path, path: &Path) -> bool {
    match (std::fs::canonicalize(root), std::fs::canonicalize(path)) {
        (Ok(root), Ok(path)) => path.starts_with(root),
        _ => false,
    }
}

/// A path for `name` inside `dir` that cannot climb out of it: the file name part only.
pub fn inside(dir: &Path, name: &str) -> Option<PathBuf> {
    let leaf = Path::new(name).file_name()?;
    Some(dir.join(leaf))
}

/// Writes a file through a temporary one beside it, so a program that is ended half way never leaves a cut-off file that
/// would be taken for a whole one. `sure` waits until the disk has it, for what cannot be fetched again.
pub fn write_whole(path: &Path, bytes: &[u8], sure: bool) -> std::io::Result<()> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU32, Ordering};
    // A name of its own for each write: two at once of the same file must not take each other's.
    static WRITES: AtomicU32 = AtomicU32::new(0);
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}-{}.tmp", std::process::id(), WRITES.fetch_add(1, Ordering::Relaxed)));
    let tmp = std::path::PathBuf::from(tmp);
    let written = std::fs::File::create(&tmp).and_then(|mut file| {
        file.write_all(bytes)?;
        if sure { file.sync_all() } else { Ok(()) }
    });
    written.and_then(|()| std::fs::rename(&tmp, path)).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vizamba-safefile-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(w, h).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = !0u32;
        for &b in data {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }

    /// A PNG header that claims `w` x `h` and holds nothing: the shape of a decompression bomb.
    fn bomb(w: u32, h: u32) -> Vec<u8> {
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(b"IHDR");
        ihdr.extend_from_slice(&w.to_be_bytes());
        ihdr.extend_from_slice(&h.to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
        let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
        out.extend_from_slice(&ihdr);
        out.extend_from_slice(&crc32(&ihdr).to_be_bytes());
        out
    }

    #[test]
    fn the_four_kinds_of_picture_are_known_by_their_first_bytes() {
        assert_eq!(image_kind(&png(2, 2)), Some(ImageKind::Png));
        assert_eq!(image_kind(&[0xFF, 0xD8, 0xFF, 0xE0]), Some(ImageKind::Jpeg));
        assert_eq!(image_kind(b"GIF89a...."), Some(ImageKind::Gif));
        assert_eq!(image_kind(b"RIFF\0\0\0\0WEBPVP8 "), Some(ImageKind::Webp));
        assert_eq!(image_kind(b"MZ\x90\0"), None);
        assert_eq!(image_kind(b"#!/bin/sh\n"), None);
        assert_eq!(image_kind(b"\x7fELF"), None);
    }

    #[test]
    fn a_program_named_like_a_picture_is_refused() {
        let dir = temp("exe");
        for (name, body) in [("a.png", b"MZ\x90\0\x03\0\0\0".to_vec()), ("b.jpg", b"\x7fELF\x02\x01\x01".to_vec()), ("c.gif", b"#!/bin/sh\nrm -rf ~\n".to_vec()), ("d.webp", b"[InternetShortcut]\nURL=file:///".to_vec())] {
            let p = dir.join(name);
            std::fs::write(&p, body).unwrap();
            assert_eq!(read_image(&p), Err(Refused::NotAPicture), "{name}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_real_picture_is_taken_whatever_its_name() {
        let dir = temp("ok");
        let p = dir.join("photo.dat");
        std::fs::write(&p, png(8, 8)).unwrap();
        assert!(read_image(&p).is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_picture_that_claims_too_many_pixels_is_refused_before_it_is_decoded() {
        assert_eq!(check_image(&bomb(60_000, 60_000)), Err(Refused::TooManyPixels));
        assert_eq!(check_image(&bomb(MAX_IMAGE_SIDE + 1, 10)), Err(Refused::TooManyPixels));
        assert_eq!(check_image(&bomb(8000, 8000)), Err(Refused::TooManyPixels), "64 million pixels in all");
        assert!(check_image(&png(64, 64)).is_ok());
    }

    #[test]
    fn a_file_over_the_size_limit_is_refused() {
        let dir = temp("big");
        let p = dir.join("big.png");
        let mut body = png(4, 4);
        body.resize(MAX_IMAGE_BYTES as usize + 1, 0);
        std::fs::write(&p, body).unwrap();
        assert_eq!(read_image(&p), Err(Refused::TooLarge));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_folder_or_a_missing_file_is_not_a_picture() {
        let dir = temp("dir");
        assert_eq!(read_image(&dir), Err(Refused::NotAFile));
        assert_eq!(read_image(&dir.join("nothing.png")), Err(Refused::Unreadable));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_link_in_a_folder_is_not_followed_out_of_it() {
        let (outside, root) = (temp("outside"), temp("root"));
        std::fs::write(outside.join("secret.png"), png(4, 4)).unwrap();
        std::os::unix::fs::symlink(outside.join("secret.png"), root.join("cover.png")).unwrap();
        std::fs::write(root.join("own.png"), png(4, 4)).unwrap();
        assert_eq!(read_image_in(&root, &root.join("cover.png")), Err(Refused::NotAFile));
        assert!(read_image_in(&root, &root.join("own.png")).is_ok());
        assert!(!is_inside(&root, &outside.join("secret.png")));
        // A picture the user picked by hand is followed to its target.
        assert!(read_image(&root.join("cover.png")).is_ok());
        std::fs::remove_dir_all(&outside).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn music_is_known_by_what_is_inside_and_a_program_is_not_music() {
        assert!(is_music(b"fLaC\0\0\0\"")); // FLAC
        assert!(is_music(b"ID3\x04\0\0\0\0\0\0"));
        assert!(is_music(&[0xFF, 0xFB, 0x90, 0x00])); // an MP3 frame
        assert!(is_music(b"OggS\0\x02\0\0\0\0\0\0"));
        assert!(is_music(b"\0\0\0\x20ftypM4A "));
        assert!(is_music(b"RIFF\x24\x08\0\0WAVEfmt "));
        assert!(is_music(&[0x1A, 0x45, 0xDF, 0xA3, 0x01]));
        assert!(!is_music(b"MZ\x90\0\x03\0\0\0\x04\0\0\0"));
        assert!(!is_music(b"\x7fELF\x02\x01\x01\0\0\0\0\0"));
        assert!(!is_music(b"#!/bin/sh\nrm -rf ~\n"));
        assert!(!is_music(b"[Desktop Entry]\nExec=/bin/sh"));
        assert!(!is_music(b""));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_named_like_a_song_is_not_music() {
        let dir = temp("music");
        std::fs::write(dir.join("real.flac"), b"fLaC\0\0\0\"").unwrap();
        std::os::unix::fs::symlink(dir.join("real.flac"), dir.join("link.flac")).unwrap();
        std::fs::write(dir.join("fake.mp3"), b"MZ\x90\0\x03\0\0\0").unwrap();
        assert!(looks_like_music(&dir.join("real.flac")));
        assert!(!looks_like_music(&dir.join("link.flac")));
        assert!(!looks_like_music(&dir.join("fake.mp3")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_name_cannot_climb_out_of_its_folder() {
        let dir = Path::new("/data/pictures");
        assert_eq!(inside(dir, "../../etc/passwd"), Some(dir.join("passwd")));
        assert_eq!(inside(dir, ".."), None);
    }

    #[test]
    fn a_file_is_written_whole_or_not_at_all() {
        let dir = std::env::temp_dir().join(format!("se-whole-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.img");
        write_whole(&file, b"old", false).unwrap();
        // Many at once of the same file: each is whole, and none fails because another took its temporary file.
        std::thread::scope(|scope| {
            for n in 0..8u8 {
                let file = &file;
                scope.spawn(move || (0..50).for_each(|_| write_whole(file, &[n; 4096], n == 0).unwrap()));
            }
        });
        let kept = std::fs::read(&file).unwrap();
        assert!(kept.len() == 4096 && kept.iter().all(|b| *b == kept[0]));
        // A write that fails leaves what was there, and nothing beside it.
        assert!(write_whole(&dir.join("no such folder/a.img"), b"x", false).is_err());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
