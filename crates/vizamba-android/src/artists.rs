//! Artists' pictures and biographies on the phone: the same store and rules as the computer's (`vizamba_core::artiststore`).

use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use vizamba_core::{artistfetch, artiststore, download::safe_file_stem, pictures};

use crate::session::Session;

/// The side of a picture in a list, and of the large one behind an artist page.
const LIST_PX: u32 = 300;
const LARGE_PX: u32 = 1200;
/// A picture narrower than this would blur behind a page.
const BACKDROP_MIN_PX: u32 = 600;

fn path_value(path: &Path) -> Value {
    Value::String(path.to_string_lossy().into_owned())
}

impl Session {
    /// The server's picture of an artist, kept as it came under the picture's own id (so a changed picture is asked for).
    /// With `fetch` off (a large picture on mobile data with "Medium covers on mobile data") only a kept one is given.
    fn server_picture(&self, id: &str, px: u32, fetch: bool) -> Option<(PathBuf, Vec<u8>)> {
        let cover = self.lib().artists.iter().find(|a| a.id == id).and_then(|a| a.cover_art.clone()).filter(|c| !vizamba_storage::is_local(c))?;
        let file = self.pictures_dir.join(format!("{}-{px}.server", safe_file_stem(&cover)));
        if let Ok(bytes) = std::fs::read(&file) {
            return Some((file, bytes));
        }
        if !fetch {
            return None;
        }
        let bytes = self.rt_block_on(self.client.as_ref()?.cover_art(&cover, px)).ok()?;
        pictures::decode_limited(&bytes)?;
        std::fs::create_dir_all(&self.pictures_dir).ok()?;
        vizamba_core::safefile::write_whole(&file, &bytes, false).ok()?;
        Some((file, bytes))
    }

    /// The file with an artist's picture for a list: the server's, unless it has none (or only its silhouette); else the one
    /// that was fetched, cut to a square. `null` without either.
    pub fn artist_picture(&self, id: &str, fetch: bool) -> Value {
        if let Some((file, bytes)) = self.server_picture(id, LIST_PX, fetch) {
            if !pictures::is_silhouette(&bytes) {
                return path_value(&file);
            }
        }
        let Some(fetched) = artiststore::load_picture(&self.about_dir, id) else { return Value::Null };
        let file = self.pictures_dir.join(format!("{}.fetched", safe_file_stem(id)));
        if !file.exists() {
            let written = pictures::square(&fetched, LIST_PX).and_then(|small| {
                std::fs::create_dir_all(&self.pictures_dir).ok()?;
                vizamba_core::safefile::write_whole(&file, &small, false).ok()
            });
            if written.is_none() {
                return Value::Null;
            }
        }
        path_value(&file)
    }

    /// The picture to lie behind an artist's page, if there is one wide enough: its file, its size and the colours of its left
    /// and right edges (as `0xRRGGBB`), which carry it on to the sides of a wider page.
    pub fn artist_backdrop(&self, id: &str, fetch: bool) -> Value {
        let found = |file: &Path, bytes: &[u8]| {
            let (w, h) = pictures::size_of(bytes).filter(|(w, _)| *w >= BACKDROP_MIN_PX)?;
            let number = |c: [u8; 3]| u32::from_be_bytes([0, c[0], c[1], c[2]]);
            let sides = pictures::edge_colours(bytes).map(|(l, r)| (number(l), number(r)));
            Some(json!({ "file": file.to_string_lossy(), "width": w, "height": h, "left": sides.map(|s| s.0), "right": sides.map(|s| s.1) }))
        };
        if let Some((file, bytes)) = self.server_picture(id, LARGE_PX, fetch) {
            if !pictures::is_silhouette(&bytes) {
                if let Some(found) = found(&file, &bytes) {
                    return found;
                }
            }
        }
        artiststore::load_picture(&self.about_dir, id).and_then(|bytes| found(&artiststore::image_path(&self.about_dir, id), &bytes)).unwrap_or(Value::Null)
    }

    /// What is kept about an artist: `{text, source, title, url, edited}`, or `null`.
    pub fn artist_about(&self, id: &str) -> Value {
        match artiststore::load(&self.about_dir, id).filter(|i| !i.text.is_empty()) {
            Some(i) => json!({ "text": i.text, "source": artistfetch::source_line(&i.source).0, "title": i.source_title, "url": i.source_url, "edited": i.edited }),
            None => Value::Null,
        }
    }

    /// Asks the sources wanted (`flags`: 1 the server, 2 Wikipedia, 4 TheAudioDB) about an artist and keeps the answer.
    /// An empty string, or why nothing came. `languages` are the user's, comma separated.
    pub fn artist_lookup(&self, id: &str, flags: u64, languages: &str) -> Value {
        let Some(name) = self.lib().artists.iter().find(|a| a.id == id).map(|a| a.name.clone()) else { return Value::String("unknown artist".into()) };
        let want = artistfetch::Wanted { server: flags & 1 != 0, wikipedia: flags & 2 != 0, audiodb: flags & 4 != 0 };
        let langs: Vec<String> = languages.split(',').filter(|l| !l.is_empty()).map(str::to_string).collect();
        let has_picture = self.server_picture(id, LIST_PX, true).is_some_and(|(_, b)| !pictures::is_silhouette(&b)) || artiststore::load_picture(&self.about_dir, id).is_some();
        let found = self.rt_block_on(artistfetch::fetch_artist(self.client.clone().filter(|_| !vizamba_storage::is_local(id)), id.to_string(), name.clone(), want, langs, !has_picture));
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        match found.and_then(|f| artiststore::keep(&self.about_dir, id, &name, &f, now).map_err(|e| e.to_string())) {
            Ok(new_picture) => {
                if new_picture {
                    let _ = std::fs::remove_file(self.pictures_dir.join(format!("{}.fetched", safe_file_stem(id))));
                }
                Value::String(String::new())
            }
            Err(e) => Value::String(e),
        }
    }
}
