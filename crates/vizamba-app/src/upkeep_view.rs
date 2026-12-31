//! Music sources > Offline files, and Advanced: the download queue, what is kept by rule, clean-up, logs and resetting.

use iced::widget::{column, row};

use vizamba_storage::auto_offline::{self, AUTO};

use super::*;

/// How many of the waiting downloads are named.
const WAITING_SHOWN: usize = 5;
const NEWEST: [u32; 4] = [0, 5, 10, 25];
/// The most room automatic files take, in MB (0: no limit).
const AUTO_ROOMS: [u64; 7] = [1024, 2048, 5120, 10240, 20480, 51200, 0];
const UNPLAYED_MONTHS: [u32; 5] = [0, 1, 3, 6, 12];
const MONTH_MS: u64 = 30 * 24 * 3600 * 1000;

/// What the files take, in bytes.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Sizes {
    pub kept: u64,
    pub automatic: u64,
    pub recent: u64,
    pub covers: u64,
    pub unused_covers: u64,
    pub unused_songs: u64,
    pub details: u64,
    pub artists: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Clearing {
    Covers,
    UnusedCovers,
    Details,
    Artists,
    UnusedSongs,
}

#[derive(Debug, Clone)]
pub(super) enum Msg {
    Pause,
    RetryFailed,
    CancelWaiting,
    AutoFavourites,
    AutoPlaylist(String),
    AutoNewest(usize),
    AutoRoom(usize),
    Unplayed(usize),
    Rules(Vec<vizamba_storage::model::OfflineAlbum>),
    Sized(Sizes),
    Clear(Clearing),
    Cleared(u64),
    /// What a smaller cache room or a new age rule deleted by itself.
    Dropped(u64),
    AskRemoveAll,
    DetailedLog,
    Outlines,
    Figures,
    SaveLog,
    LogSaved(Option<Result<(), String>>),
    AskReset,
    ApplyRules,
}

/// One choice of the age rule, in words.
fn months_words(months: u32) -> String {
    match months {
        0 => i18n::tr("Never").to_string(),
        1 => i18n::tr("1 month").to_string(),
        m => i18n::trf("{} months", &[m.to_string()]),
    }
}

fn up(m: Msg) -> Message {
    Message::Upkeep(m)
}

/// The files of `dir` that `which` picks: their size, removed when `remove`.
fn files(dir: &std::path::Path, which: &dyn Fn(&str) -> bool, remove: bool) -> u64 {
    let mut total = 0;
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = f.file_name().to_string_lossy().into_owned();
        let Ok(meta) = f.metadata() else { continue };
        if meta.is_dir() {
            total += files(&f.path(), which, remove);
        } else if which(&name) && (!remove || std::fs::remove_file(f.path()).is_ok()) {
            total += meta.len();
        }
    }
    total
}

/// Where everything lies, and which files are spoken for.
#[derive(Clone)]
struct Places {
    songs: std::path::PathBuf,
    covers: std::path::PathBuf,
    details: std::path::PathBuf,
    artists: std::path::PathBuf,
    /// Beginnings of the song file names the user keeps, that rules keep, and that anything else refers to.
    kept: HashSet<String>,
    automatic: HashSet<String>,
    referred: HashSet<String>,
    used_covers: HashSet<String>,
}

impl Places {
    fn begins(set: &HashSet<String>, name: &str) -> bool {
        name.split_once('.').is_some_and(|(stem, _)| set.contains(stem))
    }

    fn unused_song(&self, name: &str) -> bool {
        !Self::begins(&self.kept, name) && !Self::begins(&self.automatic, name) && !Self::begins(&self.referred, name)
    }

    fn unused_cover(&self, name: &str) -> bool {
        name.strip_suffix(".img").is_some_and(|stem| !self.used_covers.contains(stem))
    }

    fn sizes(&self) -> Sizes {
        let songs = |which: &dyn Fn(&str) -> bool| files(&self.songs, which, false);
        Sizes {
            kept: songs(&|n| Self::begins(&self.kept, n)),
            automatic: songs(&|n| !Self::begins(&self.kept, n) && Self::begins(&self.automatic, n)),
            recent: songs(&|n| !Self::begins(&self.kept, n) && !Self::begins(&self.automatic, n)),
            covers: files(&self.covers, &|_| true, false),
            unused_covers: files(&self.covers, &|n| self.unused_cover(n), false),
            unused_songs: songs(&|n| self.unused_song(n)),
            details: files(&self.details, &|_| true, false),
            artists: {
                let mine = self.my_biographies();
                files(&self.artists, &|n| !mine.contains_key(n), false)
            },
        }
    }

    fn clear(&self, what: Clearing) -> u64 {
        match what {
            Clearing::Covers => files(&self.covers, &|_| true, true),
            Clearing::UnusedCovers => files(&self.covers, &|n| self.unused_cover(n), true),
            // What says "these lyrics were removed" is a choice of the user, not something fetched.
            Clearing::Details => files(&self.details, &|n| !(n.ends_with(".no-server") || n.ends_with(".no-online")), true),
            Clearing::Artists => self.clear_artists(),
            Clearing::UnusedSongs => files(&self.songs, &|n| self.unused_song(n), true),
        }
    }
}

impl Places {
    /// Removes what was fetched about artists. A biography the user wrote or changed stays; its picture was fetched and goes.
    fn clear_artists(&self) -> u64 {
        let mine = self.my_biographies();
        let freed = files(&self.artists, &|n| !mine.contains_key(n), true);
        for (name, info) in mine {
            if let (true, Some(id)) = (info.has_image, name.strip_suffix(".json")) {
                let _ = crate::artist_store::save(&self.artists, id, &crate::artist_store::Info { has_image: false, ..info.clone() }, None);
            }
        }
        freed
    }

    /// The files of the biographies the user wrote or changed, by name.
    fn my_biographies(&self) -> std::collections::HashMap<String, crate::artist_store::Info> {
        std::fs::read_dir(&self.artists)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|f| {
                let name = f.file_name().into_string().ok()?;
                let info = crate::artist_store::load(&self.artists, name.strip_suffix(".json")?).filter(|i| i.edited)?;
                Some((name, info))
            })
            .collect()
    }
}

impl App {
    fn places(&self) -> Places {
        let stem = |s: &str| download::safe_file_stem(s);
        let of = |auto: bool| self.offline.iter().filter(|o| o.id.starts_with(AUTO) == auto).flat_map(|o| o.songs.iter().map(|(s, _)| stem(s))).collect::<HashSet<_>>();
        let mut referred: HashSet<String> = self.queue.entries().iter().filter_map(|t| t.path.file_name()?.to_str()?.split_once('.').map(|(s, _)| s.to_string())).collect();
        if let Some(entries) = self.storage.as_ref().and_then(|s| s.cache().entries(sm::CacheKind::Song).ok()) {
            referred.extend(entries.iter().filter_map(|e| std::path::Path::new(&e.path).file_name()?.to_str()?.split_once('.').map(|(s, _)| s.to_string())));
        }
        let mut used_covers = HashSet::new();
        if let Some(l) = &self.library {
            let ids = l.albums.iter().filter_map(|a| a.cover_art.as_ref()).chain(l.songs.iter().filter_map(|s| s.cover_art.as_ref())).chain(l.artists.iter().filter_map(|a| a.cover_art.as_ref())).chain(l.playlists.iter().filter_map(|p| p.playlist.cover_art.as_ref()));
            used_covers.extend(ids.map(|c| stem(c)));
        }
        used_covers.extend(self.local_songs.iter().filter_map(|s| s.cover.as_deref()).map(stem));
        Places { songs: self.cache_dir.clone(), covers: self.cover_dir.clone(), details: data_dir().join("lyrics-online"), artists: self.artist_dir.clone(), kept: of(false), automatic: of(true), referred, used_covers }
    }

    pub(super) fn measure_files(&self) {
        let places = self.places();
        self.spawn(async move { up(Msg::Sized(tokio::task::spawn_blocking(move || places.sizes()).await.unwrap_or_default())) });
    }

    /// Work out what the rules keep now and make the records so (the library says what the playlists and newest albums hold).
    pub(super) fn apply_rules(&mut self) {
        let (Some(library), client) = (self.library.clone(), self.server.clone()) else { return };
        let p = self.prefs.clone();
        let favourites: Vec<String> = if p.auto_favourites { self.favourites.iter().cloned().collect() } else { Vec::new() };
        if !p.auto_favourites && p.auto_playlists.is_empty() && p.auto_newest == 0 {
            self.update_inner(up(Msg::Rules(Vec::new())));
            return;
        }
        // Before the server's library has been read (the first sync failed, say) every rule would come out empty and let go of
        // what it keeps: the next sync works them out.
        if library.last_sync.is_none() {
            return;
        }
        // A server that cannot be asked changes nothing: what is kept as newest stays.
        let newest_kept = auto_offline::newest_kept(&self.offline);
        self.spawn(async move {
            // (Local songs are on this computer already.)
            let song = |id: &str| library.song(id).filter(|s| !vizamba_storage::is_local(&s.id)).map(|s| (s.id.clone(), s.suffix.clone(), s.size.unwrap_or(0)));
            let mut wanted = Vec::new();
            if !favourites.is_empty() {
                let mut ids = favourites;
                ids.sort();
                wanted.push(auto_offline::Wanted { id: "favourites".into(), name: i18n::tr("Favourites").to_string(), songs: ids.iter().filter_map(|i| song(i)).collect() });
            }
            for id in &p.auto_playlists {
                if let Some(list) = library.playlists.iter().find(|l| &l.playlist.id == id) {
                    wanted.push(auto_offline::Wanted { id: format!("playlist:{id}"), name: list.playlist.name.clone(), songs: list.song_ids.iter().filter_map(|i| song(i)).collect() });
                }
            }
            if p.auto_newest > 0 {
                let newest = match client {
                    Some(c) => c.album_list(vizamba_core::subsonic::AlbumListKind::Newest, p.auto_newest, 0).await.ok(),
                    None => None,
                };
                for album in newest.map_or(newest_kept, |list| list.into_iter().map(|a| a.id).collect()) {
                    if let Some(detail) = library.album_detail(&album) {
                        wanted.push(auto_offline::Wanted { id: format!("newest:{album}"), name: detail.album.name.clone(), songs: detail.songs.iter().filter_map(|s| song(&s.id)).collect() });
                    }
                }
            }
            up(Msg::Rules(auto_offline::records(wanted, p.auto_most_mb * 1_048_576)))
        });
    }

    /// Drop recently played songs nobody has listened to for the chosen time (kept songs are left).
    /// With `say` (the age rule was just changed) a notice tells how much was deleted.
    pub(super) fn drop_unplayed(&mut self, say: bool) {
        let months = self.prefs.unplayed_months;
        let Some(storage) = self.storage.clone().filter(|_| months > 0) else { return };
        let keep: HashSet<String> = self.offline.iter().flat_map(|o| o.songs.iter().map(|(s, _)| vizamba_storage::song_key(s))).chain(self.queue.cache_keys()).collect();
        let before = now_ms().saturating_sub(u64::from(months) * MONTH_MS);
        let drop = move || {
            let cache = storage.cache();
            let mut freed = 0;
            for e in cache.entries(sm::CacheKind::Song).unwrap_or_default() {
                if e.last_access_ms < before && !keep.contains(&e.key) && std::fs::remove_file(&e.path).is_ok() {
                    freed += e.size;
                    let _ = cache.remove(&e.key);
                }
            }
            freed
        };
        if say {
            self.spawn(async move { up(Msg::Dropped(tokio::task::spawn_blocking(drop).await.unwrap_or(0))) });
        } else {
            db_write(move || {
                drop();
            });
        }
    }

    /// Remove every kept song and record. It cannot be undone.
    pub(super) fn remove_all_offline(&mut self) {
        let places = self.places();
        let records: Vec<String> = self.offline.drain(..).map(|o| o.id).collect();
        self.write_later("forget the kept songs", move |s| records.iter().try_for_each(|id| s.cache().remove_offline_album(id).map(|_| ())));
        (self.prefs.auto_favourites, self.prefs.auto_newest) = (false, 0);
        self.prefs.auto_playlists.clear();
        self.offline_wanted.clear();
        self.offline_ready.clear();
        self.failed_downloads.clear();
        self.sync_kept();
        self.spawn(async move {
            let freed = tokio::task::spawn_blocking(move || files(&places.songs, &|n| Places::begins(&places.kept, n) || Places::begins(&places.automatic, n), true)).await.unwrap_or(0);
            up(Msg::Cleared(freed))
        });
    }

    /// Forget the waiting downloads, and take those songs out of the kept records, so nothing goes on saying that it
    /// is downloading (nor starts them again at the next start). A rule that keeps songs by itself may add them again.
    fn cancel_waiting(&mut self) {
        let cancelled: HashSet<String> = self.offline_wanted.drain(..).map(|(id, _)| id).filter(|id| !self.offline_ready.contains(id)).collect();
        let (changed, emptied) = without_songs(&mut self.offline, &cancelled);
        if !changed.is_empty() || !emptied.is_empty() {
            self.write_later("forget the cancelled downloads", move |s| {
                changed.iter().try_for_each(|o| s.cache().put_offline_album(o))?;
                emptied.iter().try_for_each(|id| s.cache().remove_offline_album(id).map(|_| ()))
            });
            self.sync_kept();
        }
    }

    /// Every setting back to its default; the login, the kept files, playlists and the layout stay.
    pub(super) fn reset_all(&mut self) {
        let before = self.snapshot();
        let fresh = before.reset();
        self.put_settings(fresh);
        self.notify_undo(i18n::tr("All settings are back to their defaults."), UndoAction::AllSettings(Box::new(before)));
    }

    /// Take a whole set of settings into the running program.
    pub(super) fn put_settings(&mut self, s: settings::Settings) {
        let title = self.custom_title;
        self.apply_settings(s);
        // The window's own title bar is put on or off through its message, which also tells the window.
        if self.custom_title != title {
            self.custom_title = title;
            self.update_inner(Message::ToggleCustomTitle);
        }
        self.apply_sound();
        self.apply_quality();
        self.apply_rules();
    }

    pub(super) fn upkeep_update(&mut self, msg: Msg) {
        match msg {
            Msg::Pause => {
                self.downloads_paused = !self.downloads_paused;
                self.pump_downloads();
            }
            Msg::RetryFailed => {
                for (song, suffix) in std::mem::take(&mut self.failed_downloads) {
                    self.cache_song(&song, suffix.as_deref());
                }
            }
            Msg::CancelWaiting => self.cancel_waiting(),
            Msg::AutoFavourites => {
                self.prefs.auto_favourites = !self.prefs.auto_favourites;
                self.apply_rules();
            }
            Msg::AutoPlaylist(id) => {
                match self.prefs.auto_playlists.iter().position(|p| *p == id) {
                    Some(i) => {
                        self.prefs.auto_playlists.remove(i);
                    }
                    None => self.prefs.auto_playlists.push(id),
                }
                self.apply_rules();
            }
            Msg::AutoNewest(i) => {
                self.prefs.auto_newest = NEWEST[i.min(NEWEST.len() - 1)];
                self.apply_rules();
            }
            Msg::AutoRoom(i) => {
                self.prefs.auto_most_mb = AUTO_ROOMS[i.min(AUTO_ROOMS.len() - 1)];
                self.apply_rules();
            }
            Msg::Unplayed(i) => {
                self.prefs.unplayed_months = UNPLAYED_MONTHS[i.min(UNPLAYED_MONTHS.len() - 1)];
                self.drop_unplayed(true);
            }
            Msg::Rules(records) => {
                let gone: Vec<String> = self.offline.iter().filter(|o| o.id.starts_with(AUTO) && !records.iter().any(|r| r.id == o.id)).map(|o| o.id.clone()).collect();
                self.offline.retain(|o| !gone.contains(&o.id));
                self.write_later("forget a kept list", move |s| gone.iter().try_for_each(|id| s.cache().remove_offline_album(id).map(|_| ())));
                for record in records {
                    let kept = record.clone();
                    self.write_later("save a kept list", move |s| s.cache().put_offline_album(&kept));
                    self.offline.retain(|o| o.id != record.id);
                    let songs = record.songs.clone();
                    self.offline.push(record);
                    for (song, suffix) in songs {
                        self.cache_song(&song, suffix.as_deref());
                    }
                }
                self.drop_unwanted_downloads();
                self.measure_files();
            }
            Msg::Sized(sizes) => self.file_sizes = Some(sizes),
            Msg::Clear(what) => {
                let places = self.places();
                if matches!(what, Clearing::Covers | Clearing::UnusedCovers) {
                    self.covers.clear();
                    self.cover_requested.clear();
                    self.cover_failed.clear();
                }
                self.spawn(async move { up(Msg::Cleared(tokio::task::spawn_blocking(move || places.clear(what)).await.unwrap_or(0))) });
            }
            Msg::Cleared(freed) => {
                self.notify(i18n::trf("{} freed.", &[human_size(freed)]));
                self.measure_files();
                self.refresh_cache_size();
                self.request_covers();
            }
            Msg::Dropped(freed) => {
                if freed > 0 {
                    self.notify(i18n::trf("{} freed.", &[human_size(freed)]));
                    self.measure_files();
                }
                self.refresh_cache_size();
            }
            Msg::AskRemoveAll => {
                let s = self.file_sizes.unwrap_or_default();
                self.choice = Some(Choice::RemoveAllOffline(s.kept + s.automatic));
            }
            Msg::DetailedLog => {
                self.prefs.detailed_log = !self.prefs.detailed_log;
                set_log_level(self.prefs.detailed_log);
            }
            Msg::Outlines => self.prefs.outlines = !self.prefs.outlines,
            Msg::Figures => self.prefs.figures = !self.prefs.figures,
            Msg::SaveLog => {
                let head = format!("Vizamba {APP_VERSION} on {}\n", std::env::consts::OS);
                self.tasks.push(Task::perform(
                    async move {
                        let file = rfd::AsyncFileDialog::new().set_title(i18n::tr("Save the log")).set_file_name("vizamba-log.txt").save_file().await?;
                        let log = log_path();
                        let mut text = head;
                        for p in [log.with_extension("log.1"), log] {
                            text.push_str(&String::from_utf8_lossy(&std::fs::read(p).unwrap_or_default()));
                        }
                        Some(file.write(vizamba_core::redact::redact(&text).as_bytes()).await.map_err(|e| e.to_string()))
                    },
                    |r| up(Msg::LogSaved(r)),
                ));
            }
            Msg::LogSaved(Some(Ok(()))) => self.notify(i18n::tr("The log is saved. Send it to the developer if you want to; nothing was sent.")),
            Msg::LogSaved(Some(Err(e))) => self.notify_error(i18n::tr("The log could not be saved."), e),
            Msg::LogSaved(None) => {}
            Msg::AskReset => self.choice = Some(Choice::ResetAll),
            Msg::ApplyRules => self.apply_rules(),
        }
    }

    /// The queue of downloads, the rules, the clean-up and what everything takes; then what is kept.
    pub(super) fn offline_upkeep<'a>(&'a self, kept: Element<'a, Message>) -> Element<'a, Message> {
        let name = |id: &str| self.library.as_ref().and_then(|l| l.song(id)).map_or_else(|| id.to_string(), |s| s.title.clone());
        let line = |words: String| -> Element<'a, Message> { text(words).size(ty::CAPTION).color(pal().text_secondary).into() };
        let button = |words: &str, m: Msg, on: bool| text_button(words.to_string(), self.accent, false).on_press_maybe(on.then(|| up(m)));
        let mut queue: Vec<Element<'a, Message>> = vec![line(i18n::trf("{} downloading, {} waiting, {} failed", &[self.downloading.len().to_string(), self.offline_wanted.len().to_string(), self.failed_downloads.len().to_string()]))];
        // Icons in one column, the names in another; a song still waiting has none.
        let row_of = |glyph: Option<char>, words: String| -> Element<'a, Message> {
            let lead: Element<'a, Message> = match glyph {
                Some(g) => icon(g, icon_size::XS).color(pal().text_secondary).into(),
                None => Space::new().into(),
            };
            row![container(lead).width(Length::Fixed(icon_size::XS)), line(words)].spacing(space::XS).align_y(Alignment::Center).into()
        };
        queue.extend(self.downloading.keys().map(|id| row_of(Some(ph::DOWNLOAD_SIMPLE), name(id))));
        queue.extend(self.offline_wanted.iter().take(WAITING_SHOWN).map(|(id, _)| row_of(None, name(id))));
        queue.extend(self.failed_downloads.iter().take(WAITING_SHOWN).map(|(id, _)| row_of(Some(ph::WARNING), name(id))));
        queue.push(
            row![
                button(if self.downloads_paused { i18n::tr("GO ON") } else { i18n::tr("PAUSE ALL") }, Msg::Pause, true),
                button(i18n::tr("RETRY FAILED"), Msg::RetryFailed, !self.failed_downloads.is_empty()),
                button(i18n::tr("CANCEL WAITING"), Msg::CancelWaiting, !self.offline_wanted.is_empty()),
            ]
            .spacing(space::XS)
            .wrap()
            .vertical_spacing(space::XS)
            .into(),
        );
        let p = &self.prefs;
        let off = |v: u32| if v == 0 { i18n::tr("Off").to_string() } else { v.to_string() };
        let mut rules: Vec<Element<'a, Message>> = vec![
            self.setting_switch_row(i18n::tr("Keep favourites offline"), i18n::tr("New favourites are downloaded."), p.auto_favourites, up(Msg::AutoFavourites)),
            self.choice_row(i18n::tr("Keep newest albums"), i18n::tr("The albums added to your server last."), NEWEST.map(off).to_vec(), NEWEST.iter().position(|v| *v == p.auto_newest).unwrap_or(0), size::ZOOM_PICK_W, |i| up(Msg::AutoNewest(i))),
            self.choice_row(
                i18n::tr("Most space for automatic files"),
                "",
                AUTO_ROOMS.map(|mb| if mb == 0 { i18n::tr("No limit").to_string() } else { format!("{} GB", mb / 1024) }).to_vec(),
                AUTO_ROOMS.iter().position(|v| *v == p.auto_most_mb).unwrap_or(3),
                size::SYNC_PICK_W,
                |i| up(Msg::AutoRoom(i)),
            ),
        ];
        let playlists = self.library.as_ref().map_or(0, |l| l.playlists.len());
        if playlists > 0 {
            rules.push(box_cell(text(i18n::tr("Keep chosen playlists")).size(ty::BODY)));
            rules.extend(self.kept_playlist_rows(KEPT_SHOWN));
            if playlists > KEPT_SHOWN {
                rules.push(self.show_all(prefs_view::Sub::KeptPlaylists, playlists));
            }
        }
        let s = self.file_sizes.unwrap_or_default();
        let clean: Vec<Element<'a, Message>> = vec![
            self.choice_row(
                i18n::tr("Remove files not played for"),
                i18n::tr("Only recently played songs; what you keep offline stays."),
                UNPLAYED_MONTHS.map(months_words).to_vec(),
                UNPLAYED_MONTHS.iter().position(|v| *v == p.unplayed_months).unwrap_or(0),
                size::SYNC_PICK_W,
                |i| up(Msg::Unplayed(i)),
            ),
            self.setting_row(i18n::tr("Unused files"), &i18n::trf("Files nothing refers to: {}", &[human_size(s.unused_songs)]), button(i18n::tr("REMOVE"), Msg::Clear(Clearing::UnusedSongs), s.unused_songs > 0)),
            self.setting_row(i18n::tr("All offline files"), &i18n::trf("{} that cannot be brought back without downloading again.", &[human_size(s.kept + s.automatic)]), button(i18n::tr("REMOVE ALL"), Msg::AskRemoveAll, !self.offline.is_empty())),
        ];
        let usage = line(i18n::trf("Kept by you {} · by rules {} · recently played {} · covers {}", &[human_size(s.kept), human_size(s.automatic), human_size(s.recent), human_size(s.covers)]));
        column![
            self.settings_group(i18n::tr("Download queue"), vec![box_cell(column(queue).spacing(space::XS))]),
            column![row![container(label(i18n::tr("Kept by rule"))).width(Length::Fill), self.restore_button(prefs_view::Group::Rules)].align_y(Alignment::Center), boxed_group(None, rules)].spacing(space::XS),
            self.settings_group(i18n::tr("Clean-up"), clean),
            self.settings_group(i18n::tr("Space used"), vec![box_cell(usage)]),
            column![label(i18n::tr("Kept offline")), kept].spacing(space::XS),
        ]
        .spacing(space::L)
        .into()
    }

    /// The playlists that can be kept by rule, each with its picture and a switch; the first `limit` of them.
    pub(super) fn kept_playlist_rows<'a>(&'a self, limit: usize) -> Vec<Element<'a, Message>> {
        let Some(library) = self.library.as_ref() else { return Vec::new() };
        library
            .playlists
            .iter()
            .take(limit)
            .map(|x| {
                let on = self.prefs.auto_playlists.contains(&x.playlist.id);
                let msg = up(Msg::AutoPlaylist(x.playlist.id.clone()));
                let for_switch = msg.clone();
                let switch = toggler(on).size(size::SWITCH).on_toggle(move |_| for_switch.clone()).style(switch_style(self.accent));
                let inside = row![self.playlist_picture(&x.playlist.id, size::ROW_COVER), text(x.playlist.name.clone()).size(ty::BODY).width(Length::Fill), switch].spacing(space::S).align_y(Alignment::Center);
                tip(button(inside).width(Length::Fill).padding([space::XS, space::M]).style(row_button(self.accent, false)).on_press(msg), i18n::tr("Click to switch it on or off"))
            })
            .collect()
    }

    pub(super) fn diagnostics_page(&self) -> Element<'_, Message> {
        let p = &self.prefs;
        boxed_group(None, vec![
            self.setting_switch_row(i18n::tr("Detailed logging"), i18n::tr("Writes much more to the log, to find a problem."), p.detailed_log, up(Msg::DetailedLog)),
            self.setting_switch_row(i18n::tr("Layout outlines"), i18n::tr("Draws a line around every box."), p.outlines, up(Msg::Outlines)),
            self.setting_switch_row(i18n::tr("Playback figures"), i18n::tr("Shows the engine's figures in a corner."), p.figures, up(Msg::Figures)),
            self.setting_row(i18n::tr("Share a log"), i18n::tr("Saves a file without passwords, tokens or addresses. Nothing is sent."), text_button(i18n::tr("SAVE THE LOG"), self.accent, false).on_press(up(Msg::SaveLog))),
        ])
    }

    pub(super) fn cleanup_page(&self) -> Element<'_, Message> {
        let s = self.file_sizes.unwrap_or_default();
        let clear = |title: &str, bytes: u64, what: Clearing| self.setting_row(title, &human_size(bytes), text_button(i18n::tr("CLEAR"), self.accent, false).on_press_maybe((bytes > 0).then(|| up(Msg::Clear(what)))));
        boxed_group(None, vec![
            clear(i18n::tr("Image cache"), s.covers, Clearing::Covers),
            clear(i18n::tr("Unused images"), s.unused_covers, Clearing::UnusedCovers),
            clear(i18n::tr("Song details from the internet"), s.details, Clearing::Details),
            clear(i18n::tr("Artist details"), s.artists, Clearing::Artists),
        ])
    }

    pub(super) fn reset_page(&self) -> Element<'_, Message> {
        boxed_group(None, vec![self.setting_row(
            i18n::tr("Reset all settings"),
            i18n::tr("Every setting goes back to its default. Your login, kept files, playlists, avoided list, own themes, equalizer profiles and window layout stay."),
            text_button(i18n::tr("RESET"), self.accent, false).on_press(up(Msg::AskReset)),
        )])
    }

    /// The engine's figures, for the corner (Advanced > Diagnostics).
    pub(super) fn figures(&self) -> String {
        i18n::trf(
            "{} · {} / {} s · queue {} · downloading {} · waiting {} · output {}",
            &[
                i18n::tr(if self.paused { "paused" } else { "playing" }).to_string(),
                format!("{:.1}", self.position),
                format!("{:.1}", self.duration),
                self.queue.len().to_string(),
                self.downloading.len().to_string(),
                self.offline_wanted.len().to_string(),
                self.output_id.as_deref().unwrap_or("?").to_string(),
            ],
        )
    }
}

/// The log file.
pub(super) fn log_path() -> std::path::PathBuf {
    data_dir().join("vizamba.log")
}

pub(super) fn set_log_level(detailed: bool) {
    log::set_max_level(if detailed { log::LevelFilter::Debug } else { log::LevelFilter::Info });
}

/// Where log lines go: the terminal and the log file (kept under `LOG_MOST` bytes, with one older file).
pub(super) struct LogTee(Option<std::fs::File>);

const LOG_MOST: u64 = 2 * 1024 * 1024;

impl LogTee {
    pub(super) fn open() -> Self {
        let path = log_path();
        let _ = std::fs::create_dir_all(data_dir());
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > LOG_MOST) {
            let _ = std::fs::rename(&path, path.with_extension("log.1"));
        }
        LogTee(std::fs::OpenOptions::new().create(true).append(true).open(path).ok())
    }
}

impl std::io::Write for LogTee {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let _ = std::io::stderr().write_all(buf);
        if let Some(f) = &mut self.0 {
            let _ = f.write_all(buf);
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        if let Some(f) = &mut self.0 {
            f.flush()?;
        }
        Ok(())
    }
}

/// Takes `gone` out of the kept records: the records that changed, and the ids of those left with nothing (removed).
fn without_songs(records: &mut Vec<sm::OfflineAlbum>, gone: &HashSet<String>) -> (Vec<sm::OfflineAlbum>, Vec<String>) {
    let (mut changed, mut emptied) = (Vec::new(), Vec::new());
    records.retain_mut(|o| {
        let before = o.songs.len();
        o.songs.retain(|(id, _)| !gone.contains(id));
        if o.songs.len() == before {
            true
        } else if o.songs.is_empty() {
            emptied.push(o.id.clone());
            false
        } else {
            changed.push(o.clone());
            true
        }
    });
    (changed, emptied)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_month_is_not_written_as_months() {
        assert_eq!(months_words(1), "1 month");
        assert_eq!(months_words(3), "3 months");
    }

    #[test]
    fn cancelled_downloads_leave_the_kept_records() {
        let record = |id: &str, songs: &[&str]| sm::OfflineAlbum { id: id.into(), name: id.into(), songs: songs.iter().map(|s| (s.to_string(), None)).collect() };
        let mut records = vec![record("a", &["1", "2"]), record("b", &["3"]), record("c", &["4"])];
        let gone = HashSet::from(["2".to_string(), "3".to_string()]);
        let (changed, emptied) = without_songs(&mut records, &gone);
        assert_eq!(changed, vec![record("a", &["1"])]);
        assert_eq!(emptied, vec!["b".to_string()]);
        assert_eq!(records, vec![record("a", &["1"]), record("c", &["4"])]);
    }

    #[test]
    fn the_artist_row_counts_only_what_its_clear_removes() {
        let dir = std::env::temp_dir().join(format!("sg-artistsize-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let info = |edited| crate::artist_store::Info { name: "A".into(), text: "words".into(), source_title: String::new(), source_url: String::new(), edited, fetched_ms: 0, has_image: false, source: String::new(), mbid: None };
        crate::artist_store::save(&dir, "mine", &info(true), None).unwrap();
        crate::artist_store::save(&dir, "fetched", &info(false), None).unwrap();
        let none = std::path::PathBuf::from("/nonexistent");
        let places = Places { songs: none.clone(), covers: none.clone(), details: none, artists: dir.clone(), kept: Default::default(), automatic: Default::default(), referred: Default::default(), used_covers: Default::default() };
        let shown = places.sizes().artists;
        assert!(shown > 0);
        assert_eq!(places.clear(Clearing::Artists), shown, "the row says what it frees");
        assert_eq!(places.sizes().artists, 0, "and nothing is left to clear");
        assert!(crate::artist_store::load(&dir, "mine").is_some(), "the edited biography stays");
        std::fs::remove_dir_all(&dir).ok();
    }
}
