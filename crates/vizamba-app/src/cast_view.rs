use std::collections::HashMap;
use std::sync::Arc;

use vizamba_cast::lan::{self, FileServer};
use vizamba_cast::session::State;
use vizamba_cast::{self as cast, Kind, Media, Renderer, Session};

use iced::widget::{column, row};

use super::*;

/// How often the network is searched while the list is open.
const SCAN_EVERY_MS: u64 = 12_000;
/// A player that did not answer for this long leaves the list.
const GONE_AFTER_MS: u64 = 40_000;
/// A cover for the player's screen.
const COVER_PX: u32 = 600;

/// What is playing on a player now.
struct Active {
    renderer: Renderer,
    session: Arc<Session>,
    /// The web server for the file being cast, when it is a file of this computer.
    serving: Option<Arc<FileServer>>,
    /// Goes up with every song sent, so an answer for an earlier one is dropped.
    load: u64,
    /// The song waiting for its web server: what to send once it runs.
    waiting_for_server: Option<(Media, u64, bool)>,
    /// The volume here before casting began, and whether the player's own has been taken over yet.
    local_volume: f32,
    took_volume: bool,
    /// What the player was last told of the volume and the mute, so a repeated call sends nothing.
    sent: Option<(f32, bool)>,
}

#[derive(Default)]
pub struct Cast {
    /// Players seen, with when.
    found: Vec<(Renderer, u64)>,
    scanning: bool,
    scan_ms: u64,
    /// The player being connected to, and which attempt it is.
    connecting: Option<(Renderer, u64)>,
    attempt: u64,
    active: Option<Active>,
    /// What went wrong with a player, by its id, in words.
    problems: HashMap<String, String>,
    /// A debug build only: how far the self-driving try-out has got (`VIZAMBA_DEBUG_CAST_DRIVE`), and when it began.
    drive: (u8, u64),
}

#[derive(Debug, Clone)]
pub enum Msg {
    Scanned(Vec<Renderer>),
    PlayThere(String),
    Connected(u64, Result<Arc<Session>, String>),
    /// The web server for the file of a song is running (for the song sent with this number) or could not start.
    Served(u64, Result<Arc<FileServer>, String>),
    /// Back to this computer: the music goes on here from where it is.
    PlayHere,
    /// Stop casting and stay silent.
    Stop,
    /// The first use: yes, look for them.
    LookForSpeakers,
    /// The switch in Settings > Playback > Speakers and screens.
    ToggleScan,
}

/// The sentences the cast library gives for what went wrong (English, as the app's other texts are keys).
const CAST_WORDS: [&str; 26] = [
    "No random numbers to make an address.",
    "That is not a file.",
    "The device closed the connection.",
    "The device could not be reached.",
    "The device could not play the song.",
    "The device could not start its player.",
    "The device did not answer.",
    "The device did not start its player.",
    "The device is still starting the song.",
    "The device refused the connection.",
    "The device sent something that is not Cast.",
    "The device stopped answering.",
    "The file is not there any more.",
    "The speaker cannot do that right now.",
    "The speaker cannot play this kind of file.",
    "The speaker could not be reached.",
    "The speaker could not find the song at its address.",
    "The speaker could not play the song.",
    "The speaker could not reach the address of the song.",
    "The speaker did not answer.",
    "The speaker is busy with something else.",
    "The speaker refused the request.",
    "The speaker's address is not usable.",
    "The speaker's answer could not be read.",
    "The speaker's answer was not what was expected.",
    "The speaker's answer was too long.",
];

/// A sentence of the cast library in the language of the program (what follows it, a code in brackets, is kept).
fn say(raw: &str) -> String {
    for key in CAST_WORDS.iter().chain(&["This speaker has no volume control to use.", "This computer has no network connection to the speaker."]) {
        if let Some(rest) = raw.strip_prefix(key) {
            return format!("{}{rest}", i18n::tr(key));
        }
    }
    raw.to_string()
}

fn glyph(r: &Renderer) -> char {
    if r.screen {
        ph::TELEVISION
    } else {
        ph::SPEAKER_HIFI
    }
}

impl App {
    /// Is the music playing on a player of the network?
    pub(super) fn cast_active(&self) -> bool {
        self.cast.active.is_some()
    }

    /// Does the player bar offer its devices button for casting (searching is on, or something is cast)?
    pub(super) fn cast_offered(&self) -> bool {
        self.cast_scan || self.cast.active.is_some()
    }

    /// The name of the player that plays now.
    pub(super) fn cast_name(&self) -> Option<&str> {
        self.cast.active.as_ref().map(|a| a.renderer.name.as_str())
    }

    /// Called every tick: searches the network now and then while the list is open (never otherwise).
    pub(super) fn cast_step(&mut self) {
        if cfg!(debug_assertions) {
            self.cast_debug_drive();
        }
        if !self.cast_scan {
            return;
        }
        let open = self.devices.menu.as_ref().is_some_and(|m| !m.is_outputs() && !m.is_for_song());
        let now = now_ms();
        if open && !self.cast.scanning && now.saturating_sub(self.cast.scan_ms) >= SCAN_EVERY_MS {
            (self.cast.scanning, self.cast.scan_ms) = (true, now);
            // A debug build can ask one address of this computer instead of the network (the pretend speaker of
            // `examples/fake_renderer.rs`), so nothing real is ever asked while it is tried.
            let seam = if cfg!(debug_assertions) { std::env::var("VIZAMBA_DEBUG_CAST_SSDP").ok().and_then(|v| v.parse::<std::net::SocketAddr>().ok()) } else { None };
            self.spawn(async move {
                let found = match seam {
                    Some(to) => cast::ssdp::discover(to, cast::SCAN).await,
                    None => cast::discover(cast::SCAN).await,
                };
                Message::Cast(Msg::Scanned(found))
            });
        }
    }

    /// A debug build only, for trying the speakers section without a pointer: with `VIZAMBA_DEBUG_CAST_DRIVE` set it
    /// plays the first local song, opens the list and plays on the first speaker found (the pretend one).
    fn cast_debug_drive(&mut self) {
        if std::env::var_os("VIZAMBA_DEBUG_CAST_DRIVE").is_none() || self.cast.drive.0 >= 3 {
            return;
        }
        let now = now_ms();
        if self.cast.drive.1 == 0 {
            self.cast.drive.1 = now;
        }
        let waited = now.saturating_sub(self.cast.drive.1);
        match self.cast.drive.0 {
            0 if waited > 6_000 => {
                self.play_local(0, false);
                self.devices_update(super::devices_view::Msg::Open);
                self.cast.drive.0 = 1;
            }
            1 => {
                if let Some(id) = self.cast.found.first().map(|(r, _)| r.id.clone()) {
                    if waited > 12_000 {
                        self.cast_update(Msg::PlayThere(id));
                        self.cast.drive.0 = 3;
                    }
                }
            }
            _ => {}
        }
    }

    /// The list is opened (or searching was just switched on): look at once.
    pub(super) fn cast_look_now(&mut self) {
        self.cast.scan_ms = 0;
    }

    /// The text of what the player bar shows as the progress: follows the player. Gives true while casting.
    pub(super) fn cast_follow(&mut self) -> bool {
        let Some(active) = &self.cast.active else { return false };
        let (session, name) = (active.session.clone(), active.renderer.name.clone());
        let status = session.status();
        self.position = status.position_ms as f64 / 1000.0;
        self.duration = match status.duration_ms {
            Some(d) => d as f64 / 1000.0,
            None => self.queue.current().and_then(|id| self.queue.meta(id)).and_then(|m| m.server_id()).and_then(|id| self.library.as_ref().and_then(|l| l.song(id))).and_then(|s| s.duration).map_or(0.0, |d| d as f64),
        };
        self.paused = matches!(status.state, State::Paused | State::Ready | State::Stopped);
        self.waiting = None;
        // The player's own volume is the one shown: the slider starts from it and follows its remote.
        if let (Some(v), false) = (status.volume, self.volume_dragging) {
            if (v - self.volume).abs() > 0.005 {
                self.volume = v;
            }
            let muted = self.muted;
            if let Some(a) = &mut self.cast.active {
                // What the player says is not sent back to it.
                (a.took_volume, a.sent) = (true, Some((v, muted)));
            }
        }
        if let Some(words) = session.take_error() {
            self.notify(i18n::trf("{}: {}", &[name.clone(), say(&words)]));
        }
        if status.lost {
            self.notify(i18n::trf("{} stopped answering, so the music plays here again.", &[name]));
            self.cast_stop(true);
            return true;
        }
        if session.take_ended() {
            self.cast_advance();
        }
        true
    }

    /// The song ended on the player: the next one of the queue is sent (there is no gapless on a player).
    fn cast_advance(&mut self) {
        if self.stop_after {
            self.stop_after = false;
            if let Some(next) = self.queue.peek_next(false) {
                self.start_at = Some((0, false));
                self.play_entry(next);
            }
            return;
        }
        let mut next = self.queue.peek_next(true);
        for _ in 0..self.queue.len() {
            match next {
                Some(id) if self.playable(id) => return self.play_entry(id),
                Some(id) => next = self.queue.next_after(id),
                None => break,
            }
        }
        // The queue has played to its end.
        self.finished = true;
        self.paused = true;
    }

    /// Play or Pause while casting; false when nothing is cast (the local player answers).
    pub(super) fn cast_toggle(&mut self) -> bool {
        let Some(active) = &self.cast.active else { return false };
        let session = active.session.clone();
        if self.finished {
            if let Some(first) = self.queue.id_at(0) {
                self.play_entry(first);
            }
            return true;
        }
        match session.status().state {
            State::Playing | State::Loading => {
                session.pause();
                self.paused = true;
            }
            State::Paused => {
                session.play();
                self.paused = false;
            }
            State::Ready | State::Stopped => {
                if let Some(current) = self.queue.current() {
                    self.play_entry(current);
                }
            }
        }
        true
    }

    /// A seek while casting; false when nothing is cast.
    pub(super) fn cast_seek(&mut self, secs: f64) -> bool {
        let Some(active) = &self.cast.active else { return false };
        active.session.seek((secs.max(0.0) * 1000.0) as u64);
        self.position = secs.max(0.0);
        self.finished = false;
        true
    }

    /// Starts the player if it was paused (a jump to a lyric line plays when the lyrics options say so).
    pub(super) fn cast_toggle_to_play(&mut self) {
        if let Some(a) = &self.cast.active {
            a.session.play();
            self.paused = false;
            self.finished = false;
        }
    }

    /// The volume slider moved: the player's volume follows (this computer's own is left as it was).
    pub(super) fn cast_volume(&mut self) {
        let now = (self.volume, self.muted);
        if let Some(a) = &mut self.cast.active {
            let before = a.sent.replace(now);
            if before.is_none_or(|(v, _)| (v - now.0).abs() > 0.004) {
                a.session.set_volume(now.0);
            }
            if before.is_none_or(|(_, m)| m != now.1) && (before.is_some() || now.1) {
                a.session.set_muted(now.1);
            }
        }
    }

    /// `play_entry` while casting: the song is made current and sent to the player instead of being played here.
    pub(super) fn cast_play_entry(&mut self, id: u64) {
        let (at, playing) = self.start_at.take().unwrap_or((0, true));
        self.queue.set_current(id);
        self.song_started(id);
        self.finished = false;
        self.waiting = None;
        self.position = at as f64 / 1000.0;
        self.paused = !playing;
        self.unstarted = None;
        self.cast_send(id, at, playing);
    }

    /// Sends entry `id` to the player that plays now.
    fn cast_send(&mut self, id: u64, at: u64, playing: bool) {
        let Some(active) = &mut self.cast.active else { return };
        active.load += 1;
        active.waiting_for_server = None;
        let load = active.load;
        let Some(meta) = self.queue.meta(id).cloned() else { return };
        let mut media = Media {
            title: meta.title.clone(),
            artist: meta.artist.clone().unwrap_or_default(),
            album: meta.album.clone().unwrap_or_default(),
            ..Media::default()
        };
        match meta.server_id() {
            Some(song_id) => {
                let Some(client) = self.server.clone() else {
                    self.notify(i18n::tr("Casting a song of your server needs the server."));
                    return;
                };
                match server_stream(&client, song_id) {
                    Ok(url) => media.url = url,
                    Err(why) => {
                        self.notify(why);
                        return;
                    }
                }
                media.mime = cast::mime_for(meta.suffix.as_deref().unwrap_or("mp3")).to_string();
                media.art_url = meta.cover_art.as_deref().map(|c| client.cover_art_url(c, Some(COVER_PX)).to_string());
                media.duration_ms = self.library.as_ref().and_then(|l| l.song(song_id)).and_then(|s| s.duration).map(|d| d as u64 * 1000);
                if let Some(a) = &self.cast.active {
                    a.session.load(media, at, playing);
                }
            }
            None => {
                // A file of this computer: a web server for just that file, on the interface facing the player.
                let Some(path) = self.queue.get(id).map(|t| t.path.clone()) else { return };
                media.mime = cast::mime_for(path.extension().and_then(|e| e.to_str()).unwrap_or("mp3")).to_string();
                let Some(peer) = active.renderer.ip() else { return };
                active.waiting_for_server = Some((media.clone(), at, playing));
                let mime = media.mime.clone();
                self.spawn(async move {
                    let result = match lan::local_ip_towards(peer).await {
                        Some(bind) => FileServer::start(path, &mime, bind).await.map(Arc::new).map_err(|e| e.0),
                        None => Err("This computer has no network connection to the speaker.".to_string()),
                    };
                    Message::Cast(Msg::Served(load, result))
                });
            }
        }
    }

    /// This computer's own volume, also while the slider shows a speaker's.
    pub(super) fn own_volume(&self) -> f32 {
        self.cast.active.as_ref().map_or(self.volume, |a| a.local_volume)
    }

    /// Stops casting. With `resume_here` the music goes on on this computer from where the player is, playing or paused as
    /// it was; without, this computer stays silent and paused.
    pub(super) fn cast_stop(&mut self, resume_here: bool) {
        let Some(active) = self.cast.active.take() else { return };
        let (status, volume) = (active.session.status(), active.local_volume);
        let was_playing = matches!(status.state, State::Playing | State::Loading) && !self.finished;
        drop(active);
        self.volume = volume;
        self.apply_volume();
        self.cast.problems.clear();
        match (resume_here, self.queue.current()) {
            (true, Some(current)) => {
                self.start_at = Some((status.position_ms, was_playing));
                self.play_entry(current);
            }
            _ => {
                self.paused = true;
            }
        }
    }

    pub(super) fn cast_update(&mut self, msg: Msg) {
        match msg {
            Msg::Scanned(list) => {
                self.cast.scanning = false;
                let now = now_ms();
                for r in list {
                    match self.cast.found.iter_mut().find(|(f, _)| f.id == r.id) {
                        Some(slot) => *slot = (r, now),
                        None => self.cast.found.push((r, now)),
                    }
                }
                let keep = self.cast.active.as_ref().map(|a| a.renderer.id.clone());
                self.cast.found.retain(|(r, seen)| now.saturating_sub(*seen) < GONE_AFTER_MS || keep.as_deref() == Some(r.id.as_str()));
                self.cast.found.sort_by(|(a, _), (b, _)| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.id.cmp(&b.id)));
            }
            Msg::LookForSpeakers => {
                self.cast_scan = true;
                self.cast_look_now();
            }
            Msg::ToggleScan => {
                self.cast_scan = !self.cast_scan;
                if self.cast_scan {
                    self.cast_look_now();
                } else {
                    // What was found is forgotten; what plays keeps playing.
                    let keep = self.cast.active.as_ref().map(|a| a.renderer.id.clone());
                    self.cast.found.retain(|(r, _)| keep.as_deref() == Some(r.id.as_str()));
                    self.cast.scanning = false;
                }
            }
            Msg::PlayThere(id) => {
                let Some((renderer, _)) = self.cast.found.iter().find(|(r, _)| r.id == id).cloned() else { return };
                if self.cast.connecting.is_some() {
                    return;
                }
                self.cast.problems.remove(&id);
                // A song of the server is fetched by the player itself: it must be able to reach the server.
                if self.queue.current().and_then(|c| self.queue.meta(c)).and_then(|m| m.server_id()).is_some() {
                    if let Some(host) = self.server.as_ref().and_then(|c| url_host(c.address())) {
                        if cast::is_loopback_host(&host) {
                            self.cast.problems.insert(id, i18n::trf("{} cannot reach your server at “{}”. Use the server’s address on your network in Settings > Server.", &[renderer.name, host]));
                            return;
                        }
                    }
                }
                self.cast.attempt += 1;
                let attempt = self.cast.attempt;
                self.cast.connecting = Some((renderer.clone(), attempt));
                self.spawn(async move { Message::Cast(Msg::Connected(attempt, Session::connect(&renderer).await.map(Arc::new).map_err(|e| e.0))) });
            }
            Msg::Connected(attempt, result) => {
                let Some((renderer, _)) = self.cast.connecting.take_if(|(_, a)| *a == attempt) else { return };
                match result {
                    Err(words) => {
                        self.cast.problems.insert(renderer.id.clone(), say(&words));
                    }
                    Ok(session) => {
                        // Moving from one player to another leaves the first one (its volume is the local one still).
                        let local_volume = self.cast.active.take().map_or(self.volume, |a| a.local_volume);
                        let (position_ms, playing, current) = (self.position_ms_now(), self.shows_pause(), self.queue.current());
                        // This computer goes silent where it is.
                        self.ensure_player();
                        if let Some(p) = &self.player {
                            p.set_paused(true);
                        }
                        self.cast.active = Some(Active { renderer: renderer.clone(), session, serving: None, load: 0, waiting_for_server: None, local_volume, took_volume: false, sent: None });
                        match current {
                            Some(id) => {
                                self.start_at = Some((position_ms, playing));
                                self.play_entry(id);
                            }
                            None => self.paused = true,
                        }
                    }
                }
            }
            Msg::Served(load, result) => {
                let Some(active) = &mut self.cast.active else { return };
                if active.load != load {
                    return;
                }
                match (result, active.waiting_for_server.take()) {
                    (Ok(server), Some((mut media, at, playing))) => {
                        media.url = server.url();
                        active.session.load(media, at, playing);
                        // The old song's server goes only now: the player may still be reading it until the new one is sent.
                        active.serving = Some(server);
                    }
                    (Err(words), _) => {
                        let name = active.renderer.name.clone();
                        self.notify(i18n::trf("{}: {}", &[name, say(&words)]));
                    }
                    _ => {}
                }
            }
            Msg::PlayHere => self.cast_stop(true),
            Msg::Stop => {
                if let Some(a) = &self.cast.active {
                    a.session.stop();
                }
                self.cast_stop(false);
            }
        }
    }

    /// Where the song is now, in milliseconds.
    fn position_ms_now(&self) -> u64 {
        if self.finished {
            0
        } else {
            (self.position.max(0.0) * 1000.0) as u64
        }
    }

    /// The list under the "Speakers and screens" title for the devices popover: the rows and their total height.
    /// `inner` is the card's inner width.
    pub(super) fn cast_rows(&self, inner: f32) -> (Element<'_, Message>, f32) {
        let note = |words: String, width: f32| self.popover_note(words, width, size::CAPTION_LINE_H + space::XS);
        if !self.cast_scan && self.cast.active.is_none() {
            let (words, words_h) = note(i18n::tr("Look for speakers and screens on your network (Chromecast and UPnP/DLNA)? This sends searches to your local network, and nothing to the internet.").to_string(), inner);
            let go = text_button(i18n::tr("LOOK FOR SPEAKERS"), self.accent, false).on_press(Message::Cast(Msg::LookForSpeakers));
            return (column![words, go].spacing(space::XS).into(), words_h + space::XS + size::BUTTON_H);
        }
        if self.cast.found.is_empty() {
            let words = if self.cast.scanning || self.cast.scan_ms == 0 { i18n::tr("Looking for speakers and screens…") } else { i18n::tr("No speakers or screens found. They must be on the same network as this computer.") };
            return note(words.to_string(), inner);
        }
        let can_start = self.queue.current().is_some();
        let mut list = column![].spacing(0.0);
        for (r, _) in &self.cast.found {
            let here = self.cast.active.as_ref().is_some_and(|a| a.renderer.id == r.id);
            let connecting = self.cast.connecting.as_ref().is_some_and(|(c, _)| c.id == r.id);
            let problem = self.cast.problems.get(&r.id);
            let (line, line_color): (String, Color) = if here {
                match self.cast.active.as_ref().map(|a| a.session.status().state) {
                    Some(State::Playing) => (i18n::tr("Playing there").to_string(), self.accent),
                    Some(State::Paused) => (i18n::tr("Paused there").to_string(), pal().text_secondary),
                    Some(State::Loading) => (i18n::tr("Starting…").to_string(), pal().text_secondary),
                    _ => (i18n::tr("Connected").to_string(), pal().text_secondary),
                }
            } else if connecting {
                (i18n::tr("Connecting…").to_string(), pal().text_secondary)
            } else if let Some(p) = problem {
                (p.clone(), pal().text_secondary)
            } else {
                (if r.model.is_empty() { kind_name(r.kind).to_string() } else { r.model.clone() }, pal().text_secondary)
            };
            let words_w = inner - icon_size::M - space::S;
            let (name_shown, line_shown) = (fit(&r.name, words_w, ty::BODY), fit(&line, words_w, ty::CAPTION));
            let one = |words: &str, size_px: f32| text(words.to_string()).size(size_px).wrapping(iced::widget::text::Wrapping::None);
            let mut second = row![].spacing(space::XS).align_y(Alignment::Center);
            if problem.is_some() && !here && !connecting {
                second = second.push(icon(ph::WARNING, icon_size::XS).color(pal().text_secondary));
            }
            second = second.push(cut_tip(&line, &line_shown, clip::clip(one(&line_shown, ty::CAPTION).color(line_color))));
            let who = row![
                container(icon(glyph(r), icon_size::M).color(if here { self.accent } else { pal().text_secondary })).width(Length::Fixed(icon_size::M)),
                column![cut_tip(&r.name, &name_shown, clip::clip(one(&name_shown, ty::BODY))), second].spacing(space::XXS),
            ]
            .spacing(space::S)
            .align_y(Alignment::Center);
            let mut buttons = row![Space::new().width(Length::Fixed(icon_size::M + space::S - space::XS))].spacing(space::XS);
            if here {
                buttons = buttons.push(text_button(i18n::tr("PLAY HERE"), self.accent, false).on_press(Message::Cast(Msg::PlayHere)));
                buttons = buttons.push(text_button(i18n::tr("STOP"), self.accent, false).on_press(Message::Cast(Msg::Stop)));
            } else {
                let ready = can_start && self.cast.connecting.is_none();
                buttons = buttons.push(Self::gate(text_button(i18n::tr("PLAY THERE"), self.accent, false).on_press_maybe(ready.then(|| Message::Cast(Msg::PlayThere(r.id.clone())))), ready));
            }
            list = list.push(container(column![who, buttons].spacing(space::XS)).height(Length::Fixed(size::DEVICE_ROW_H)).align_y(Alignment::Center));
        }
        let rows_h = self.cast.found.len() as f32 * size::DEVICE_ROW_H;
        let (words, words_h) = note(i18n::tr("Songs are sent one after another. There is no gapless or crossfade on a speaker.").to_string(), inner - icon_size::M - space::S);
        let words: Element<'_, Message> = container(words).padding(iced::Padding { left: icon_size::M + space::S, ..iced::Padding::ZERO }).into();
        (column![list, words].spacing(space::XS).into(), rows_h + space::XS + words_h)
    }

    /// The tooltip of the player bar's devices button while casting.
    pub(super) fn cast_button_tip(&self) -> Option<String> {
        self.cast_name().map(|n| i18n::trf("Playing on {}", &[n.to_string()]))
    }
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Upnp => i18n::tr("UPnP speaker"),
        Kind::Cast => i18n::tr("Chromecast"),
    }
}

/// The host of an address, for saying where the server is.
fn url_host(address: &str) -> Option<String> {
    let rest = address.split_once("://").map_or(address, |(_, r)| r);
    let host = rest.split(['/', '?']).next()?.rsplit('@').next()?;
    let host = if host.starts_with('[') { host.split(']').next().map(|h| format!("{h}]"))? } else { host.split(':').next()?.to_string() };
    (!host.is_empty()).then_some(host)
}

/// The address a player fetches a song of the server from: the `stream` call with the login's token and salt (the
/// password is never in it), without the format switch the app's own calls carry. A server that only this computer can
/// reach is refused in words.
fn server_stream(client: &vizamba_core::subsonic::Client, song_id: &str) -> Result<String, String> {
    if !client.supports(vizamba_core::subsonic::Feature::Casting) {
        return Err(i18n::tr("A speaker cannot play songs from a Jellyfin server yet.").to_string());
    }
    let mut url = client.stream_url(song_id, 0);
    if let Some(host) = url.host_str() {
        if cast::is_loopback_host(host) {
            return Err(i18n::trf("The speaker cannot reach your server at “{}”. Use the server’s address on your network in Settings > Server.", &[host.to_string()]));
        }
    }
    let kept: Vec<(String, String)> = url.query_pairs().filter(|(k, _)| k != "f").map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
    url.query_pairs_mut().clear().extend_pairs(kept);
    Ok(url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_library_sentences_keep_their_code_and_are_translated() {
        assert_eq!(say("The speaker cannot play this kind of file. (714)"), "The speaker cannot play this kind of file. (714)");
        assert_eq!(say("Something else"), "Something else");
        for file in [include_str!("i18n/tr.tsv"), include_str!("i18n/es.tsv")] {
            for key in CAST_WORDS.iter().chain(&["This speaker has no volume control to use.", "This computer has no network connection to the speaker."]) {
                assert!(file.lines().any(|l| l.split('\t').next() == Some(*key) && l.split('\t').nth(1).is_some_and(|t| !t.is_empty())), "no translation of: {key}");
            }
        }
    }

    #[test]
    fn the_cast_library_words_are_all_listed() {
        // Every plain sentence the library can give is in the list, so none is shown untranslated.
        let source = [include_str!("../../vizamba-cast/src/upnp.rs"), include_str!("../../vizamba-cast/src/castv2.rs"), include_str!("../../vizamba-cast/src/lan.rs"), include_str!("../../vizamba-cast/src/session.rs")].join("\n");
        for line in source.lines().filter(|l| !l.trim_start().starts_with("//") && !l.contains("assert")) {
            for part in line.split('"').skip(1).step_by(2) {
                let sentence = part.starts_with("The device ") || part.starts_with("The speaker ") || part.starts_with("This speaker ") || part.starts_with("The file ") || part.starts_with("That is not");
                if sentence && part.ends_with('.') && !part.contains('{') {
                    assert!(CAST_WORDS.contains(&part) || part == "This speaker has no volume control to use.", "not in CAST_WORDS: {part}");
                }
            }
        }
    }

    #[test]
    fn the_host_of_an_address() {
        assert_eq!(url_host("https://music.example.com/navidrome/").as_deref(), Some("music.example.com"));
        assert_eq!(url_host("http://192.168.1.4:4533").as_deref(), Some("192.168.1.4"));
        assert_eq!(url_host("http://localhost:4533/").as_deref(), Some("localhost"));
        assert_eq!(url_host("http://[::1]:4533/").as_deref(), Some("[::1]"));
        assert_eq!(url_host("http://me@nas/").as_deref(), Some("nas"));
    }

    #[test]
    fn a_stream_address_has_the_token_and_the_salt_and_never_the_password() {
        let client = vizamba_core::subsonic::Client::new("http://192.168.1.4:4533", "ana", "hunter2-secret").unwrap();
        let url = server_stream(&client, "song-1").unwrap();
        assert!(url.starts_with("http://192.168.1.4:4533/rest/stream?"), "{url}");
        for part in ["u=ana", "id=song-1", "t=", "s=", "v="] {
            assert!(url.contains(part), "{part} in {url}");
        }
        assert!(!url.contains("hunter2") && !url.contains("p="), "no password in the address: {url}");
        assert!(!url.contains("f=json"), "{url}");
    }

    #[test]
    fn a_server_that_only_this_computer_reaches_is_refused_in_words() {
        let client = vizamba_core::subsonic::Client::new("http://localhost:4533", "ana", "pw").unwrap();
        let why = server_stream(&client, "s").unwrap_err();
        assert!(why.contains("localhost") && why.contains("Settings > Server"), "{why}");
    }
}
