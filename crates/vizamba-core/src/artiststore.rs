//! What is kept about artists: a biography and a picture, one pair of files each.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Info {
    pub name: String,
    pub text: String,
    pub source_title: String,
    pub source_url: String,
    pub edited: bool,
    pub fetched_ms: i64,
    pub has_image: bool,
    #[serde(default)]
    pub source: String,
    /// The MusicBrainz id the server gave, kept even when it had no text (the library does not carry it).
    #[serde(default)]
    pub mbid: Option<String>,
}

fn safe(id: &str) -> String {
    crate::download::safe_file_stem(id)
}

pub fn info_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{}.json", safe(id)))
}

pub fn image_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{}.img", safe(id)))
}

pub fn load(dir: &Path, id: &str) -> Option<Info> {
    serde_json::from_slice(&std::fs::read(info_path(dir, id)).ok()?).ok()
}

/// A picture that can be shown safely: it decodes within the limits of `pictures::decode_limited`
/// (a small file that claims a huge size is refused, so it can never exhaust the memory).
pub fn safe_picture(bytes: &[u8]) -> bool {
    crate::pictures::decode_limited(bytes).is_some()
}

/// Write a picture through a temporary file, so a half-written one is never kept.
fn write_picture(dir: &Path, id: &str, bytes: &[u8]) -> std::io::Result<()> {
    if !safe_picture(bytes) {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "the picture is too big or not a picture"));
    }
    let tmp = image_path(dir, id).with_extension("img.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(tmp, image_path(dir, id))
}

/// A saved picture, if it is still safe to show (a file kept by an older version is checked too).
pub fn load_picture(dir: &Path, id: &str) -> Option<Vec<u8>> {
    std::fs::read(image_path(dir, id)).ok().filter(|b| safe_picture(b))
}

pub fn save(dir: &Path, id: &str, info: &Info, image: Option<&[u8]>) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    if let Some(bytes) = image {
        // A picture that is refused does not stop the text from being kept.
        let _ = write_picture(dir, id, bytes);
    }
    let tmp = info_path(dir, id).with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(info).map_err(std::io::Error::other)?)?;
    std::fs::rename(tmp, info_path(dir, id))
}

/// The picture to show for an artist: the server's, unless there is none or it is only its silhouette; else the one that was
/// fetched.
pub fn best_picture(server: Option<Vec<u8>>, dir: &Path, id: &str) -> Option<(Vec<u8>, bool)> {
    match server.filter(|b| !crate::pictures::is_silhouette(b)) {
        Some(bytes) => Some((bytes, true)),
        None => load_picture(dir, id).map(|b| (b, false)),
    }
}

/// Keeps what a lookup found. A biography the user edited is never replaced. Says whether a picture came with it.
pub fn keep(dir: &Path, id: &str, name: &str, found: &crate::artistfetch::Fetched, now_ms: i64) -> std::io::Result<bool> {
    let picture = found.image.as_deref().filter(|b| safe_picture(b));
    let known = load(dir, id);
    if found.text.is_empty() || known.as_ref().is_some_and(|k| k.edited) {
        if let Some(bytes) = picture {
            save_image(dir, id, bytes)?;
        }
        return Ok(picture.is_some());
    }
    let info = Info {
        name: name.to_string(),
        text: found.text.clone(),
        source_title: found.title.clone(),
        source_url: found.url.clone(),
        edited: false,
        fetched_ms: now_ms,
        has_image: picture.is_some() || load_picture(dir, id).is_some(),
        source: found.source.clone(),
        mbid: found.mbid.clone().or_else(|| known.and_then(|k| k.mbid)),
    };
    save(dir, id, &info, picture)?;
    Ok(picture.is_some())
}

pub fn save_image(dir: &Path, id: &str, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    write_picture(dir, id, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A PNG of `w` x `h` pixels with no image data: tiny on disk, huge if it were decoded.
    fn png_header(w: u32, h: u32) -> Vec<u8> {
        let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, b'I', b'H', b'D', b'R'];
        out.extend_from_slice(&w.to_be_bytes());
        out.extend_from_slice(&h.to_be_bytes());
        out.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        out
    }

    #[test]
    fn a_picture_bomb_is_never_kept_or_shown() {
        let dir = std::env::temp_dir().join(format!("sg-artist-bomb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let bomb = png_header(60_000, 60_000);
        assert!(!safe_picture(&bomb));
        assert!(save_image(&dir, "a1", &bomb).is_err());
        assert!(!image_path(&dir, "a1").exists());
        // An older version may have kept one: it is not shown.
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(image_path(&dir, "a2"), &bomb).unwrap();
        assert!(load_picture(&dir, "a2").is_none());
        // A real (small) picture is kept and shown.
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(4, 4).write_to(&mut png, image::ImageFormat::Png).unwrap();
        save_image(&dir, "a3", png.get_ref()).unwrap();
        assert!(load_picture(&dir, "a3").is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn information_is_saved_per_artist_and_read_back_with_its_picture() {
        let dir = std::env::temp_dir().join(format!("sg-artist-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let info = Info { name: "Motive".into(), text: "Text".into(), source_title: "Motive (band)".into(), source_url: "https://example.org".into(), edited: false, fetched_ms: 1, has_image: true, source: String::new(), mbid: None };
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(2, 2).write_to(&mut png, image::ImageFormat::Png).unwrap();
        save(&dir, "ar/1", &info, Some(png.get_ref())).unwrap();
        assert_eq!(load(&dir, "ar/1"), Some(info.clone()));
        assert_eq!(&std::fs::read(image_path(&dir, "ar/1")).unwrap(), png.get_ref());
        assert_eq!(load(&dir, "other"), None);
        let edited = Info { text: "Mine".into(), edited: true, ..info };
        save(&dir, "ar/1", &edited, None).unwrap();
        assert_eq!(load(&dir, "ar/1").unwrap().text, "Mine");
        assert!(image_path(&dir, "ar/1").exists(), "editing the text keeps the picture");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
