use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use vizamba_core::animcover::{self, Animation};

use super::*;

/// The frames of the album that is open.
struct Shown {
    cover: String,
    frames: Vec<iced::widget::image::Handle>,
    delays_ms: Vec<u32>,
    since: Instant,
}

#[derive(Default)]
pub(super) struct AnimCover {
    shown: Option<Shown>,
    /// The covers being fetched and decoded now (not asked for twice at once).
    pending: HashSet<String>,
    /// The covers that do not move (or may not): not asked for again until the program restarts. One that moves is not in
    /// here: it comes back from the cover folder each time its page is opened.
    still: HashSet<String>,
}

impl AnimCover {
    /// Whether the cover of the page that is open has to be asked for now: it is wanted, it is not on show already, it is not
    /// on its way, and it is not known to be still.
    fn next_request(&mut self, wanted: Option<&str>) -> Option<String> {
        let id = wanted?;
        if self.shown.as_ref().is_some_and(|s| s.cover == id) || self.pending.contains(id) || self.still.contains(id) {
            return None;
        }
        self.pending.insert(id.to_string());
        Some(id.to_string())
    }

    /// An answer came: the cover is no longer on its way, and one that does not move is remembered as such.
    fn answered(&mut self, id: &str, moves: bool) {
        self.pending.remove(id);
        if !moves {
            self.still.insert(id.to_string());
        }
    }
}

#[derive(Debug, Clone)]
pub(super) enum Msg {
    /// The switch in Settings.
    Set(bool),
    /// A cover's frames, or nothing when it does not move (or is not allowed to).
    Ready(String, Option<Arc<Animation>>),
    /// Time for the next frame to be drawn.
    Frame,
}

fn up(m: Msg) -> Message {
    Message::AnimCover(m)
}

/// The names of the files that keep what was found for a cover: the animated picture itself, and the mark that it is a still one.
fn files(dir: &std::path::Path, id: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let stem = download::safe_file_stem(id);
    (dir.join(format!("{stem}.anim")), dir.join(format!("{stem}.still")))
}

impl App {
    /// Whether animated covers may be shown at all now: the switch is on and things are allowed to move.
    fn anim_cover_allowed(&self) -> bool {
        self.animated_covers && self.animations
    }

    /// The cover of the album page that is open, the one large cover there is on the computer.
    fn anim_cover_wanted(&self) -> Option<String> {
        if !self.anim_cover_allowed() || self.nav == Nav::Settings || self.all_page.is_some() {
            return None;
        }
        self.album_page.as_ref()?.album.cover_art.clone().filter(|c| !c.is_empty())
    }

    pub(super) fn anim_cover_update(&mut self, m: Msg) {
        match m {
            Msg::Set(on) => {
                if self.animated_covers == on {
                    return;
                }
                self.animated_covers = on;
                if !on {
                    self.anim_cover.shown = None;
                }
            }
            Msg::Ready(id, found) => {
                self.anim_cover.answered(&id, found.is_some());
                // Only what is still wanted is kept: the page may have been left while the file was read.
                if self.anim_cover_wanted().as_deref() != Some(id.as_str()) {
                    return;
                }
                self.anim_cover.shown = found.map(|a| Shown {
                    cover: id,
                    frames: a.frames.iter().map(|f| iced::widget::image::Handle::from_rgba(a.width, a.height, f.rgba.clone())).collect(),
                    delays_ms: a.delays_ms(),
                    since: Instant::now(),
                });
            }
            Msg::Frame => {}
        }
    }

    /// After every message: let go of the frames when their page is gone, and ask for the cover of the page that came.
    pub(super) fn anim_cover_sync(&mut self) {
        let wanted = self.anim_cover_wanted();
        // The frames of a page that was left are let go (a page that is opened again reads them back from the cover folder).
        if self.anim_cover.shown.as_ref().is_some_and(|s| Some(s.cover.as_str()) != wanted.as_deref()) || wanted.is_none() {
            self.anim_cover.shown = None;
        }
        let Some(id) = self.anim_cover.next_request(wanted.as_deref()) else { return };
        let (dir, client) = (self.cover_dir.clone(), self.server.clone());
        self.spawn(async move {
            let bytes = anim_bytes(&dir, &id, client).await;
            // Decoding is the work: off the interface's thread.
            let decoded = match bytes {
                Some(b) => tokio::task::spawn_blocking(move || animcover::decode(&b).ok().map(Arc::new)).await.ok().flatten(),
                None => None,
            };
            up(Msg::Ready(id, decoded))
        });
    }

    /// The picture to draw for `cover` now, if it is the one moving. `None`: draw the still cover.
    pub(super) fn anim_cover_handle(&self, cover: Option<&str>) -> Option<&iced::widget::image::Handle> {
        let shown = self.anim_cover.shown.as_ref().filter(|s| Some(s.cover.as_str()) == cover)?;
        if !self.anim_cover_allowed() {
            return None;
        }
        shown.frames.get(animcover::frame_at(&shown.delays_ms, shown.since.elapsed().as_millis() as u64))
    }

    /// Whether a frame has to be asked for: only while a moving cover is on the page that is open.
    pub(super) fn anim_cover_running(&self) -> bool {
        self.anim_cover_allowed() && self.anim_cover.shown.is_some() && self.anim_cover_wanted().as_deref() == self.anim_cover.shown.as_ref().map(|s| s.cover.as_str())
    }

    /// The switch of Settings > Appearance > Colour and motion: it applies at once, so it is not part of the page's draft.
    pub(super) fn animated_covers_row(&self) -> Element<'_, Message> {
        self.setting_switch_row(
            i18n::tr("Animated covers"),
            i18n::tr("An album's large cover moves when its file is animated (a GIF or WebP). Lists and small covers always stay still."),
            self.animated_covers,
            up(Msg::Set(!self.animated_covers)),
        )
    }
}

/// An animated cover's file: from the cover folder when it was fetched before, else from this computer's own files (an id of
/// `local-…`, kept at the scan) or asked of the server. `None`: it does not move, or may not.
async fn anim_bytes(dir: &std::path::Path, id: &str, client: Option<Arc<vizamba_core::subsonic::Client>>) -> Option<Vec<u8>> {
    let (anim, still) = files(dir, id);
    if let Ok(bytes) = std::fs::read(&anim) {
        return Some(bytes);
    }
    if still.exists() || vizamba_storage::is_local(id) || id.starts_with("local-") {
        return None;
    }
    let found = client?.cover_art_animated(id).await.ok()?;
    let _ = std::fs::create_dir_all(dir);
    match &found {
        Some(bytes) => {
            let _ = write_whole(&anim, bytes);
        }
        // Remembered, so the next visit costs nothing.
        None => {
            let _ = write_whole(&still, b"");
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moving_cover_plays_again_each_time_its_page_is_opened() {
        let mut a = AnimCover::default();
        // Open: asked once, and not again while it is on its way.
        assert_eq!(a.next_request(Some("al-1")), Some("al-1".to_string()));
        assert_eq!(a.next_request(Some("al-1")), None);
        // It arrives and moves.
        a.answered("al-1", true);
        a.shown = Some(Shown { cover: "al-1".into(), frames: Vec::new(), delays_ms: vec![100, 100], since: Instant::now() });
        assert_eq!(a.next_request(Some("al-1")), None, "on show");
        // Leave the page: the frames go, and the cover is wanted no more.
        a.shown = None;
        assert_eq!(a.next_request(None), None);
        // Open it again: it is asked for again (it comes back from the cover folder).
        assert_eq!(a.next_request(Some("al-1")), Some("al-1".to_string()));
    }

    #[test]
    fn a_cover_that_does_not_move_is_not_asked_for_again() {
        let mut a = AnimCover::default();
        assert!(a.next_request(Some("al-2")).is_some());
        a.answered("al-2", false);
        assert_eq!(a.next_request(Some("al-2")), None);
        assert!(a.next_request(Some("al-3")).is_some(), "another album is");
    }

    #[test]
    fn an_answer_for_a_page_that_was_left_is_still_remembered() {
        let mut a = AnimCover::default();
        assert!(a.next_request(Some("al-4")).is_some());
        // The page is left before the answer comes; the answer says it moves.
        a.answered("al-4", true);
        assert!(a.next_request(Some("al-4")).is_some(), "so it can be shown the next time");
    }
}
