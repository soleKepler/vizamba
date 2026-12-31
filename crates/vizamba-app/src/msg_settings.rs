//! Messages from settings: outputs, sound, the equalizer, online sources and updates.

use super::*;

impl App {
    pub(super) fn on_settings(&mut self, msg: Message) {
        match msg {
            // Every output there is gets listed, whether or not the sound has been to it.
            Message::LostOutputSeen(seen) => {
                // A stream that died without its output going away (an audio server restart) counts as a lost output.
                let how = match vizamba_audio::moved_with_pick(self.output_id.as_deref(), self.output_pick.as_deref(), &seen) {
                    vizamba_audio::Moved::Same => vizamba_audio::Moved::Unplugged,
                    other => other,
                };
                if how == vizamba_audio::Moved::Unplugged && self.pick_gone(&seen) {
                    let name = self.output_pick.as_ref().and_then(|id| self.prefs.outputs.get(id)).map(|o| o.name.clone()).unwrap_or_default();
                    self.output_notice = Some(i18n::trf("{} is gone, so Vizamba uses the system's output.", &[name]));
                    self.output_pick = None;
                    // The output that was chosen went away: back to the system's choice.
                    self.output_id = seen.current.clone();
                }
                self.after_output_moved(how, self.device_was_playing);
                self.device_judged = true;
                self.device_retry_ms = 0;
                self.update_inner(Message::OutputsSeen(seen));
                self.recover_lost_device();
            }
            Message::OutputsSeen(seen) => {
                if seen.all.is_empty() {
                    return;
                }
                // The stream lived through the move (PipeWire takes it along to the new default): the settings still decide.
                // Only a change is acted on here: an output that looks gone in one look (the system's list failed once) must
                // not pause the music; a real unplug ends the stream and goes through `recover_lost_device`.
                let judged = vizamba_audio::moved_with_pick(self.output_id.as_deref(), self.output_pick.as_deref(), &seen);
                if self.device_resume.is_none() && self.player.is_some() && self.shows_pause() && judged == vizamba_audio::Moved::Changed {
                    self.after_output_moved(vizamba_audio::Moved::Changed, true);
                }
                // The output the user chose is gone: back to the system's choice, as "Pause when the output goes away" says. One
                // look that lacks it is not enough (the system's list may have failed once): it must be missing twice running.
                self.pick_missed = if self.output_pick.is_some() && judged == vizamba_audio::Moved::Unplugged { self.pick_missed + 1 } else { 0 };
                if self.pick_missed >= 2 && self.device_resume.is_none() && seen.current.is_some() {
                    self.pick_missed = 0;
                    let playing = self.player.is_some() && self.shows_pause();
                    let name = self.output_pick.as_ref().and_then(|id| self.prefs.outputs.get(id)).map(|o| o.name.clone()).unwrap_or_default();
                    self.output_pick = None;
                    self.output_id = seen.current.clone();
                    if playing && !self.keep_playing_on_device_loss {
                        self.paused = true;
                        if let Some(p) = &self.player {
                            p.set_paused(true);
                        }
                    }
                    // Said whether it plays or not: the next Play must not surprise the user with another output.
                    let words = i18n::trf("{} is gone, so Vizamba uses the system's output.", &[name]);
                    if self.player.is_some() {
                        self.output_notice = Some(words);
                    } else {
                        self.notify_auto(words);
                    }
                    self.reopen_player();
                }
                for found in &seen.all {
                    let kind = match found.kind {
                        vizamba_audio::Kind::Speaker => settings::OutputKind::Speaker,
                        vizamba_audio::Kind::Earphones => settings::OutputKind::Earphones,
                        vizamba_audio::Kind::Headset => settings::OutputKind::Headset,
                    };
                    let entry = self.prefs.outputs.entry(found.id.clone()).or_default();
                    if entry.name != found.name || entry.kind != kind {
                        entry.name = found.name.clone();
                        entry.kind = kind;
                    }
                }
                self.outputs_here = seen.all.iter().map(|f| f.id.clone()).collect();
                if seen.current.is_some() {
                    self.output_system = seen.current.clone();
                }
                let now = self.output_pick.clone().or(seen.current);
                if now.is_some() && self.output_id != now {
                    self.output_id = now;
                    self.apply_sound();
                }
                #[cfg(debug_assertions)]
                self.debug_output_steps();
            }
            Message::PickOutput(id) => {
                self.devices.menu = None;
                self.pick_output(id);
            }
            Message::ChooseCacheDir => {
                self.tasks.push(Task::perform(
                    async { rfd::AsyncFileDialog::new().set_title(i18n::tr("Choose where songs are kept")).pick_folder().await.map(|f| f.path().to_path_buf()) },
                    Message::CacheDirPicked,
                ));
            }
            Message::CacheDirPicked(path) => {
                if let Some(path) = path {
                    // In a folder of its own, so nothing of the user's is ever moved or removed.
                    self.choice = Some(Choice::MoveCache(path.join("vizamba-songs")));
                }
            }
            Message::CacheMoved(to, result) => match result {
                Ok(()) => {
                    self.prefs.cache_dir = Some(to.display().to_string());
                    self.cache_dir = to;
                    self.reconcile_cache();
                    self.apply_quality();
                    self.preload_next();
                    self.notify(i18n::tr("The songs are in their new place."));
                }
                Err(e) => self.notify_error(i18n::tr("The songs could not be moved; the folder is unchanged."), e),
            },
            Message::SettingsCategory(c) => {
                self.hex_typed = None;
                self.clear_settings_search();
                if self.nav == Nav::Settings && (self.settings_cat != c || self.settings_sub.is_some()) {
                    self.remember_page();
                }
                self.apply_typed();
                self.gap_text = gap_words(self.gap_ms);
                self.settings_cat = c;
                self.settings_sub = None;
                self.scroll_page(0.0);
            }
            Message::Prefs(m) => self.prefs_update(m),
            Message::Theme(m) => self.theme_update(m),
            Message::Upkeep(m) => self.upkeep_update(m),
            Message::ToggleKeepPlayingOnDeviceLoss => self.keep_playing_on_device_loss = !self.keep_playing_on_device_loss,
            // Fading and overlapping are one engine setting (`CROSSFADE_OPTIONS`) offered as two rows: choosing one turns the
            // other off, and "Off" in one leaves the other as it is. Fading: off, 3 s, 6 s; overlap: off, 4 s, 8 s.
            Message::SetFade(i) => {
                self.crossfade = match i {
                    1 | 2 => i,
                    _ if self.crossfade > 2 => self.crossfade,
                    _ => 0,
                };
                if i != 0 {
                    self.prefs.smart_fade = false;
                }
                self.apply_transition();
            }
            Message::SetOverlap(i) => {
                self.crossfade = match i {
                    1 | 2 => i + 2,
                    _ if self.crossfade <= 2 => self.crossfade,
                    _ => 0,
                };
                self.apply_transition();
            }
            Message::GapSlider(secs) => {
                self.set_gap((secs.max(0.0) * 1000.0).round() as u32);
                self.gap_text = gap_words(self.gap_ms);
            }
            Message::GapInput(typed) => {
                let typed: String = typed.chars().filter(|c| c.is_ascii_digit() || *c == '.' || *c == ',').take(GAP_TYPED_MAX).collect();
                if typed.is_empty() {
                    // An erased field is "no pause"; while a countdown runs it waits for Enter, so that retyping a number does
                    // not end the wait on the way.
                    if self.waiting.is_none() {
                        self.set_gap(0);
                    }
                    self.gap_text = typed;
                } else if let Some(ms) = parse_gap(&typed) {
                    self.set_gap(ms);
                    // What is past the most allowed is shown as the most.
                    self.gap_text = if parse_gap_unclamped(&typed).is_some_and(|v| v > GAP_MAX_MS as f64) { gap_words(GAP_MAX_MS) } else { typed };
                } else {
                    self.gap_text = typed;
                }
            }
            Message::GapSubmit => {
                if self.gap_text.is_empty() {
                    self.set_gap(0);
                }
                self.gap_text = gap_words(self.gap_ms);
            }
            Message::VolumeEdit => {
                self.volume_edit = Some(((self.volume * 100.0).round() as u32).to_string());
                let id = iced::widget::Id::new(VOLUME_FIELD);
                self.tasks.push(iced::widget::operation::focus(id.clone()));
                self.tasks.push(iced::widget::operation::select_all(id));
            }
            Message::VolumeEditInput(typed) => {
                if self.volume_edit.is_some() {
                    self.volume_edit = Some(typed.chars().filter(|c| c.is_ascii_digit() || *c == '%').take(VOLUME_TYPED_MAX).collect());
                }
            }
            Message::VolumeEditDone => self.apply_volume_edit(),
            Message::VolumeEditCancel => self.volume_edit = None,
            _ => debug_assert!(false, "routed to the wrong place"),
        }
    }

    pub(super) fn on_online(&mut self, msg: Message) {
        match msg {
            Message::EqToggle => {
                self.eq_on = !self.eq_on;
                self.apply_eq();
            }
            Message::EqBand(i, v) => {
                if let Some(g) = self.eq_gains.get_mut(i) {
                    *g = ((v * 2.0).round() / 2.0).clamp(-vizamba_audio::eq::MAX_DB, vizamba_audio::eq::MAX_DB);
                    self.eq_on = true;
                    self.apply_eq();
                }
            }
            Message::EqProfile(name) => {
                if let Some(p) = equalizer::all(&self.eq_profiles).into_iter().find(|p| p.name == name.0) {
                    let gains = equalizer::gains_array(&p.gains);
                    let before = (self.eq_gains, self.eq_chosen.take(), self.eq_on);
                    self.eq_gains = gains;
                    self.eq_chosen = Some(p.name.clone());
                    self.eq_on = true;
                    self.apply_eq();
                    // (Choosing a profile replaces sliders that may have been set by hand.)
                    if before.0 != gains {
                        self.notify_undo(i18n::trf("The equalizer is set to “{}”.", &[equalizer::ProfileName(p.name).to_string()]), UndoAction::EqSliders(Box::new(before)));
                    }
                }
            }
            Message::OpenSaveEq => {
                self.dialog_input = eq_save_name(&self.eq_name(), self.eq_chosen.as_deref());
                self.dialog = Some(Dialog::SaveEq);
            }
            Message::SaveEq => {
                let name = self.dialog_input.trim().to_string();
                match equalizer::save(&mut self.eq_profiles, &name, &self.eq_gains) {
                    Ok(()) => {
                        self.dialog = None;
                        self.eq_chosen = self.eq_profiles.iter().find(|p| p.name.eq_ignore_ascii_case(&name)).map(|p| p.name.clone());
                        self.notify(i18n::trf("Saved the equalizer profile “{}”.", &[(name).to_string()]));
                    }
                    Err(why) => self.notify(why),
                }
            }
            Message::DeleteEqProfile => {
                let current = self.eq_name();
                if let Some(k) = self.eq_profiles.iter().position(|p| p.name == current) {
                    let gone = self.eq_profiles.remove(k);
                    self.eq_chosen = None;
                    self.notify_undo(i18n::trf("Deleted the profile “{}”. The sliders stay where they are.", &[(current).to_string()]), UndoAction::EqProfile(gone));
                }
            }
            Message::OpenUrl(url) => {
                if artist_store::openable(&url) {
                    self.dialog = Some(Dialog::ExternalLink(url));
                }
            }
            Message::OpenUrlNow(url) => {
                if matches!(&self.dialog, Some(Dialog::ExternalLink(open)) if *open == url) {
                    self.dialog = None;
                    artist_store::open_url(&url);
                }
            }
            Message::GenerateArtistInfo => {
                let Some(page) = &self.artist_page else { return };
                if self.artist_fetching.is_some() {
                    return;
                }
                let want = self.online_wanted();
                if !want.any() {
                    self.notify(i18n::tr("Biographies are switched off. Turn a source on in Settings > Online."));
                    return;
                }
                let (id, name) = (page.id.clone(), page.name.clone());
                // The server's silhouette is no picture.
                let need_image = page.cover_art.as_ref().is_none_or(|c| self.artist_no_picture.contains(c)) && artist_store::load_picture(&self.artist_dir, &id).is_none();
                self.artist_fetching = Some(id.clone());
                let (client, langs) = (self.server.clone(), online_cache::user_languages());
                self.spawn(async move {
                    let result = online::fetch_artist(client, id.clone(), name.clone(), want, langs, need_image).await;
                    Message::ArtistInfoFetched(id, name, result, false)
                });
            }
            Message::ArtistInfoFetched(id, name, result, quiet) => {
                if self.artist_fetching.as_deref() == Some(id.as_str()) {
                    self.artist_fetching = None;
                }
                if quiet && artist_store::load(&self.artist_dir, &id).is_some() {
                    return;
                }
                match result {
                    Ok(found) if !found.text.is_empty() => {
                        let info = artist_store::Info {
                            name,
                            text: found.text,
                            source_title: found.title,
                            source_url: found.url,
                            edited: false,
                            fetched_ms: now_ms() as i64,
                            has_image: found.image.as_deref().is_some_and(artist_store::safe_picture) || artist_store::load_picture(&self.artist_dir, &id).is_some(),
                            source: found.source.clone(),
                            mbid: found.mbid.clone(),
                        };
                        let new_picture = found.image.is_some();
                        match artist_store::save(&self.artist_dir, &id, &info, found.image.as_deref()) {
                            Ok(()) => {
                                if self.artist_page.as_ref().is_some_and(|p| p.id == id) {
                                    self.load_artist_info(&id);
                                }
                                if new_picture {
                                    self.forget_artist_picture(&id);
                                }
                                if !quiet {
                                    self.notify(i18n::trf("Added the biography. {}", &[online::source_words(&found.source)]));
                                }
                            }
                            Err(e) => self.notify_error(i18n::trf("Could not save the biography: {}", &[(e).to_string()]), &e),
                        }
                    }
                    Ok(found) => {
                        if let Some(bytes) = found.image {
                            match artist_store::save_image(&self.artist_dir, &id, &bytes) {
                                Ok(()) => {
                                    if self.artist_page.as_ref().is_some_and(|p| p.id == id) {
                                        self.load_artist_info(&id);
                                    }
                                    self.forget_artist_picture(&id);
                                    if !quiet {
                                        self.notify(i18n::tr("Added a picture for the artist."));
                                    }
                                }
                                // A picture that is too big to show safely is not an error to report.
                                Err(e) if e.kind() == std::io::ErrorKind::InvalidData => self.notify(i18n::tr("The picture for this artist is too large to show.")),
                                Err(e) => self.notify_error(i18n::trf("Could not save the picture: {}", &[(e).to_string()]), &e),
                            }
                        }
                    }
                    Err(e) => {
                        if !quiet {
                            let hint = if self.online_wikipedia || !e.contains("nothing was found") { "" } else { i18n::tr(" Wikipedia is switched off in Settings > Online.") };
                            self.notify_error(i18n::trf("Could not get the biography: {}.{}", &[(e).to_string(), (hint).to_string()]), &e);
                        }
                    }
                }
            }
            Message::ToggleOnline(source) => {
                match source {
                online::Source::ServerBio => self.online_server_bio = !self.online_server_bio,
                online::Source::Wikipedia => self.online_wikipedia = !self.online_wikipedia,
                online::Source::AudioDb => self.online_audiodb = !self.online_audiodb,
                online::Source::Lrclib => {
                    self.online_lrclib = !self.online_lrclib;
                    if self.online_lrclib {
                        // Songs that had nothing while the switch was off are asked for again.
                        let empty: Vec<u64> = self.lyrics.iter().filter(|(_, l)| l.is_none()).map(|(id, _)| *id).collect();
                        for id in &empty {
                            self.lyrics.remove(id);
                            self.lyrics_requested.remove(id);
                        }
                        if let Some(id) = self.queue.current() {
                            if empty.contains(&id) {
                                self.request_lyrics(id);
                            } else if self.has_plain_lyrics(id) {
                                // Lyrics without times: look for a version with times now.
                                self.start_online_lyrics(id);
                            }
                        }
                    }
                }
            }
                self.fill_sources_changed();
            }
            Message::OpenOnlineSettings => self.open_settings(SettingsCategory::Online, Some(prefs_view::Sub::Lookups)),
            Message::LeaveLook(keep) => self.leave_look(keep),
            Message::RemoveSongLyrics => {
                let Some(SongLyrics { key, there: Some(kind), .. }) = self.song_info_lyrics.clone() else { return };
                if let Err(e) = lyricsmarks::remove(&self.online_lyrics_dir, &key, kind) {
                    self.notify_error(i18n::trf("Could not remove the lyrics: {}", &[e.to_string()]), e.to_string());
                    return;
                }
                if kind == lyricsmarks::Kind::Online {
                    online_cache::forget(&self.online_lyrics_dir, &key);
                }
                self.reload_lyrics(&key);
                self.notify(i18n::tr("Removed those lyrics from this song."));
            }
            Message::BringBackSongLyrics => {
                let Some(SongLyrics { key, .. }) = self.song_info_lyrics.clone() else { return };
                if let Err(e) = lyricsmarks::bring_back(&self.online_lyrics_dir, &key) {
                    self.notify_error(i18n::trf("Could not bring the lyrics back: {}", &[e.to_string()]), e.to_string());
                    return;
                }
                self.reload_lyrics(&key);
                self.notify(i18n::tr("Lyrics are allowed on this song again."));
            }
            Message::Fill(m) => self.fill_update(m),
            Message::Mixes(m) => self.mixes_update(m),
            Message::Discover(m) => self.discover_update(m),
            Message::Radio(m) => self.radio_update(m),
            Message::AnimCover(m) => self.anim_cover_update(m),
            Message::Reach(m) => self.reach_update(m),
            Message::Smart(m) => self.smart_update(m),
            Message::PartySync(m) => self.party_ui_update(m),
            _ => debug_assert!(false, "routed to the wrong place"),
        }
    }

    pub(super) fn on_upkeep(&mut self, msg: Message) {
        match msg {
            Message::CacheSize(bytes) => self.cache_used = Some(bytes),
            Message::ClearCache => {
                let Some(storage) = self.storage.clone() else { return };
                let mut keep = self.queue.cache_keys();
                keep.extend(self.downloading.keys().map(|id| vizamba_storage::song_key(id)));
                let local_covers = self.local_cover_keys();
                self.spawn(async move {
                    let freed = tokio::task::spawn_blocking(move || {
                        evict_files(&storage, sm::CacheKind::Song, 0, &keep) + evict_files(&storage, sm::CacheKind::Cover, 0, &local_covers)
                    })
                    .await
                    .unwrap_or(0);
                    Message::CacheCleared(freed)
                });
            }
            Message::CacheCleared(freed) => {
                self.notify(i18n::trf("Cache cleared: {} freed.", &[(human_size(freed)).to_string()]));
                self.refresh_cache_size();
            }
            Message::ToggleAutoUpdate => self.auto_update = !self.auto_update,
            Message::CheckUpdate(manual) => {
                if !self.update.can_check() {
                    return;
                }
                let Some(platform) = update::Platform::current().map(|p| if installed_prefix().is_some() { update::Platform::LinuxInstalled } else { p }) else {
                    if manual {
                        self.notify(i18n::tr("Updates are not available on this system."));
                    }
                    return;
                };
                self.update = UpdateState::Checking;
                let remember = self.updates_dir().join("latest-release.json");
                self.spawn(async move {
                    match update::check(&update::client(), UPDATE_REPO, APP_VERSION, platform, &remember).await {
                        Ok(found) => Message::UpdateChecked(manual, Ok(found), false),
                        Err(update::Error::RateLimited { minutes }) => Message::UpdateChecked(
                            manual,
                            Err(i18n::trf("GitHub allows only a few update checks an hour from one network. Try again in {} minutes.", &[minutes.to_string()])),
                            true,
                        ),
                        Err(e) => Message::UpdateChecked(manual, Err(e.to_string()), false),
                    }
                });
            }
            Message::UpdateChecked(manual, result, limited) => match result {
                Ok(Some(release)) => {
                    self.update_hidden = None;
                    if !can_replace_itself() {
                        self.update = UpdateState::External(release);
                    } else if self.auto_update {
                        self.start_update_download(release, false);
                    } else {
                        self.update = UpdateState::Available(release);
                    }
                }
                Ok(None) => {
                    self.update = UpdateState::UpToDate;
                    if manual {
                        self.notify(i18n::tr("You have the newest version."));
                    }
                }
                Err(e) => {
                    self.update = if manual { UpdateState::Failed(e.clone()) } else { UpdateState::Idle };
                    if manual && limited {
                        // Not a fault of the program: no error log for it.
                        self.notify(e);
                    } else if manual {
                        self.notify_error(i18n::trf("Could not check for updates: {}", &[(e).to_string()]), &e);
                    }
                }
            },
            Message::DownloadUpdate => {
                let UpdateState::Available(release) = self.update.clone() else { return };
                if !self.update.can_download() {
                    return;
                }
                self.start_update_download(release, false);
            }
            Message::CancelUpdate => {
                if let UpdateState::Downloading(release, false, _) = self.update.clone() {
                    if let Some(task) = self.update_abort.take() {
                        task.abort();
                    }
                    self.update = UpdateState::Available(release);
                }
            }
            // (A download that was stopped just as it ended: its answer is not wanted any more.)
            Message::UpdateDownloaded(release, ..) if !matches!(&self.update, UpdateState::Downloading(r, ..) if r.version == release.version) => {}
            Message::UpdateDownloaded(release, install, result) => match result {
                Ok(file) if install => {
                    self.update_file = Some((release.clone(), file.clone()));
                    self.spawn(async move { Message::UpdateInstalled(tokio::task::spawn_blocking(move || verified_apply_update(&release, &file)).await.map_err(|e| e.to_string()).and_then(|r| r)) });
                }
                Ok(file) => {
                    self.update_file = Some((release.clone(), file.clone()));
                    self.update = UpdateState::Ready(release, file);
                }
                Err(e) => {
                    self.update = UpdateState::Failed(e.clone());
                    self.notify_error(i18n::trf("The update could not be downloaded: {}", &[(e).to_string()]), &e);
                }
            },
            Message::RestartToUpdate => {
                let UpdateState::Ready(release, file) = self.update.clone() else { return };
                self.update = UpdateState::Downloading(release.clone(), true, std::sync::Arc::new(update::Progress::new()));
                self.spawn(async move { Message::UpdateInstalled(tokio::task::spawn_blocking(move || verified_apply_update(&release, &file)).await.map_err(|e| e.to_string()).and_then(|r| r)) });
            }
            Message::HideUpdateBox => {
                self.update_hidden = match &self.update {
                    UpdateState::Available(r) | UpdateState::Ready(r, _) | UpdateState::Downloading(r, ..) => Some(r.version.clone()),
                    _ => None,
                };
            }
            Message::UpdateInstalled(result) => match result {
                Ok(()) => self.quit(),
                Err(e) => {
                    self.update = match self.update_file.clone() {
                        Some((release, file)) => UpdateState::Ready(release, file),
                        None => UpdateState::Failed(e.clone()),
                    };
                    self.notify_error(i18n::trf("The update was not installed: {}", &[(e).to_string()]), &e);
                }
            },
            _ => debug_assert!(false, "routed to the wrong place"),
        }
    }
}

/// What the "save profile" box starts with: the own profile the sliders are at, or the one they were moved from.
fn eq_save_name(current: &str, chosen: Option<&str>) -> String {
    let own = |name: &str| !equalizer::is_preset(name) && name != equalizer::CUSTOM;
    match current {
        equalizer::CUSTOM => chosen.filter(|c| own(c)),
        name => Some(name).filter(|c| own(c)),
    }
    .unwrap_or_default()
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_keeps_the_name_of_the_profile_being_edited() {
        assert_eq!(eq_save_name(equalizer::CUSTOM, Some("Night")), "Night");
        assert_eq!(eq_save_name("Night", None), "Night");
        assert_eq!(eq_save_name(equalizer::CUSTOM, Some("Bass boost")), "");
        assert_eq!(eq_save_name("Bass boost", Some("Bass boost")), "");
        assert_eq!(eq_save_name(equalizer::CUSTOM, None), "");
    }
}
