use std::cell::Cell;

use vizamba_core::activity::{self as act, Device, DeviceCommand, DeviceInfo, DeviceKind, DeviceSong, NowOn};
use vizamba_core::subsonic::Song;

use iced::widget::{column, row};

use super::*;

/// How often the list is asked while it is open.
const LIST_MS: u64 = 3_000;
/// After a failed inbox request the next one waits this long.
const RETRY_MS: u64 = 10_000;
/// A device asked for its music has this long to send it.
const ASK_MS: u64 = 15_000;
/// A service without devices is asked again this often (it may have been updated).
const OLD_RETRY_MS: u64 = 5 * 60_000;
/// The longest name a device can be given.
const NAME_MAX: usize = 40;

/// What is on its way to another device.
#[derive(Default)]
struct Sending {
    /// How many songs of the queue stay behind.
    left_behind: usize,
    phone: bool,
    /// The one song sent with "Play on…": the music here goes on.
    one: Option<String>,
}

/// The open list of devices.
pub struct Menu {
    /// Where it was asked for (a song's menu); the player bar's button has its own anchor.
    at: Option<Point>,
    /// The one song to play elsewhere; without it the whole queue moves.
    song: Option<Box<Song>>,
    /// The list of sound outputs, not of devices (from the playing song's right-click menu).
    outputs: bool,
}

impl Menu {
    /// Is this the bar button's list while a file of this device plays, which takes the button away?
    pub(super) fn is_stale(&self, playing_local: bool) -> bool {
        self.at.is_none() && playing_local
    }

    /// Is this the list under the player bar's devices button?
    pub(super) fn is_from_bar(&self) -> bool {
        self.at.is_none()
    }

    /// Is this the list of sound outputs rather than of devices?
    pub(super) fn is_outputs(&self) -> bool {
        self.outputs
    }

    /// Is this the list for one song's "Play on…"?
    pub(super) fn is_for_song(&self) -> bool {
        self.song.is_some()
    }
}

#[derive(Default)]
pub struct Devices {
    /// Goes up when the service or the login changes, so answers for the old one are dropped.
    generation: u64,
    /// What the service was last told, and when.
    told: Option<DeviceInfo>,
    told_ms: u64,
    telling: bool,
    /// The service knows this device, so its inbox can be asked.
    known: bool,
    /// The service is too old to carry devices, or it is known to carry them (until then they are not offered).
    old: bool,
    supported: bool,
    checking: bool,
    checked_ms: u64,
    waiting: bool,
    wait_after_ms: u64,
    list: Vec<Device>,
    listed_ms: u64,
    listing: bool,
    /// The list has been answered at least once for this service.
    listed: bool,
    /// A device was asked for its music (its id, name, and when); what it sends then plays, and silence is said.
    asked: Option<(String, String, u64)>,
    /// Of the hand-over on its way.
    sending: Sending,
    error: String,
    pub menu: Option<Menu>,
    /// Where the player bar's devices button was drawn.
    pub anchor: Cell<Rectangle>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Open,
    OpenFor(Box<Song>),
    OpenOutputs,
    Close,
    Checked(u64, Result<bool, String>),
    Told(u64, DeviceInfo, Result<(), String>),
    /// What was left for this computer, with the list of devices as it is then (for the sender's name).
    Inbox(u64, Result<(Option<DeviceCommand>, Option<Vec<Device>>), String>),
    Listed(u64, Result<Vec<Device>, String>),
    PlayThere(String),
    PlayHere(String),
    /// The music was left for the named device (`false`: it was not there).
    Sent(u64, String, Result<bool, String>),
    Asked(u64, String, Result<bool, String>),
    ToggleShow,
    Name(String),
    Ignore,
}

type Service = Arc<tokio::sync::Mutex<act::ActivityClient>>;

/// Waits at the service for what another device leaves. The wait is made on a copy of the client, so other calls go on meanwhile.
async fn wait_inbox(service: Service, auth: SessionAuth, id: String) -> Result<(Option<DeviceCommand>, Option<Vec<Device>>), String> {
    let mut copy = {
        let mut c = service.lock().await;
        if !c.has_session() {
            service_sign_in(&mut c, &auth).await?;
        }
        c.clone()
    };
    let command = match copy.inbox(&id, act::INBOX_WAIT_SECS).await {
        Err(act::Error::SessionExpired) => {
            copy = {
                let mut c = service.lock().await;
                service_sign_in(&mut c, &auth).await?;
                c.clone()
            };
            copy.inbox(&id, act::INBOX_WAIT_SECS).await.map_err(|e| e.to_string())?
        }
        other => other.map_err(|e| e.to_string())?,
    };
    let list = match &command {
        Some(_) => copy.devices().await.ok(),
        None => None,
    };
    Ok((command, list))
}

fn shown_name(name: &str, kind: DeviceKind) -> String {
    if !name.is_empty() {
        return name.to_string();
    }
    i18n::tr(match kind {
        DeviceKind::Computer => "Computer",
        DeviceKind::Phone => "Phone",
    })
    .to_string()
}

/// The icon of what an output is (one icon, one meaning: the same as Settings > Playback > Outputs).
pub(super) fn output_glyph(kind: settings::OutputKind) -> char {
    match kind {
        settings::OutputKind::Speaker => ph::SPEAKER_HIFI,
        settings::OutputKind::Earphones => ph::HEADPHONES,
        settings::OutputKind::Headset => ph::HEADSET,
    }
}

fn kind_icon(kind: DeviceKind) -> char {
    match kind {
        DeviceKind::Computer => ph::LAPTOP,
        DeviceKind::Phone => ph::DEVICE_MOBILE,
    }
}

/// What your other devices are told plays here: nothing about a song that is only on this device.
pub(super) fn now_on(meta: &queue::Meta, playing: bool) -> Option<NowOn> {
    if meta.id.as_deref().is_some_and(vizamba_storage::is_local) {
        return None;
    }
    Some(NowOn {
        title: meta.title.chars().filter(|c| !c.is_control()).take(200).collect(),
        artist: meta.artist.clone().unwrap_or_default().chars().filter(|c| !c.is_control()).take(200).collect(),
        playing,
        movable: meta.server_id().is_some(),
    })
}

fn as_song(s: &DeviceSong) -> Option<Song> {
    let some = |t: &String| (!t.is_empty()).then(|| t.clone());
    serde_json::from_value(serde_json::json!({
        "id": s.id, "title": s.title, "artist": some(&s.artist), "album": some(&s.album), "duration": s.duration,
        "coverArt": s.cover_art, "suffix": s.suffix,
    }))
    .ok()
}

fn handed(s: &Song) -> DeviceSong {
    DeviceSong {
        id: s.id.clone(),
        title: s.title.clone(),
        artist: s.artist.clone().unwrap_or_default(),
        album: s.album.clone().unwrap_or_default(),
        duration: s.duration.unwrap_or(0),
        cover_art: s.cover_art.clone(),
        suffix: s.suffix.clone(),
    }
}

/// What goes to another device: the songs, which one plays, where in it, and whether it plays.
struct Outgoing {
    songs: Vec<DeviceSong>,
    index: usize,
    position_ms: u64,
    playing: bool,
    /// How many songs of the queue stay behind: music files of this computer, and what is over the limit.
    left_behind: usize,
}

impl App {
    /// A remark in the devices popover, as high as its words need in `width` and at least `least` (the card's height
    /// is worked out from it).
    pub(super) fn popover_note<'a>(&self, words: String, width: f32, least: f32) -> (Element<'a, Message>, f32) {
        let h = (Self::lyric_rows(&words, ty::CAPTION, width) as f32 * size::CAPTION_LINE_H + space::XS).max(least);
        (container(text(words).size(ty::CAPTION).color(pal().text_secondary).width(Length::Fill)).height(Length::Fixed(h)).align_y(Alignment::Center).into(), h)
    }

    /// The devices belong to the service and the login: start over when either changes.
    pub(super) fn reset_devices(&mut self) {
        let d = &mut self.devices;
        d.generation += 1;
        (d.told, d.told_ms, d.telling, d.known, d.old, d.waiting, d.wait_after_ms) = (None, 0, false, false, false, false, 0);
        (d.supported, d.checking, d.checked_ms) = (false, false, 0);
        (d.listed_ms, d.listing, d.listed, d.asked) = (0, false, false, None);
        d.list.clear();
        d.error.clear();
    }

    /// Is there an Activity service to carry devices at all (set up, and signed in to a server)?
    fn has_service(&self) -> bool {
        self.activity_client.is_some() && self.server.is_some()
    }

    /// Does the player bar have its devices button: for the user's own devices (not for a file of this computer, which
    /// cannot move) or for speakers and screens on the network (a file of this computer can be cast).
    pub(super) fn devices_button_wanted(&self) -> bool {
        (self.can_use_devices() && !self.playing_local()) || self.cast_offered()
    }

    /// May the devices be offered (the service is there and new enough)?
    pub(super) fn can_use_devices(&self) -> bool {
        self.has_service() && self.devices.supported
    }

    fn my_device(&self) -> DeviceInfo {
        let now = self.queue.current().and_then(|id| self.queue.meta(id)).and_then(|m| now_on(m, self.shows_pause()));
        DeviceInfo { name: self.device_name.trim().to_string(), kind: DeviceKind::Computer, now }
    }

    /// Called every tick: tell the service about this computer, keep one request waiting for it, and keep an open list fresh.
    pub(super) fn devices_step(&mut self) {
        let (Some(service), Some(client)) = (self.activity_client.clone(), self.server.clone()) else { return };
        let now = now_ms();
        let generation = self.devices.generation;
        if self.devices.asked.as_ref().is_some_and(|(_, _, at)| now.saturating_sub(*at) >= ASK_MS) {
            if let Some((_, name, _)) = self.devices.asked.take() {
                self.notify(i18n::trf("Nothing came from {}.", &[name]));
            }
        }
        // Nothing of the devices is offered until the service has said it carries them.
        if !self.devices.supported {
            let pause = if self.devices.old { OLD_RETRY_MS } else { ACTIVITY_POLL_MS };
            if !self.devices.checking && (self.devices.checked_ms == 0 || now.saturating_sub(self.devices.checked_ms) >= pause) {
                (self.devices.checking, self.devices.checked_ms) = (true, now);
                let (service, auth) = (service, client.auth_for_service());
                self.spawn(async move { Message::Devices(Msg::Checked(generation, service_call(service, auth, |c| Box::pin(async move { c.supports_devices().await })).await)) });
            }
            return;
        }
        if self.show_devices {
            let info = self.my_device();
            let pause = if self.devices.told.as_ref() != Some(&info) { ACTIVITY_MIN_GAP_MS } else { ACTIVITY_POLL_MS };
            if !self.devices.telling && now.saturating_sub(self.devices.told_ms) >= pause {
                (self.devices.telling, self.devices.told_ms) = (true, now);
                let (service, auth, id, sent) = (service.clone(), client.auth_for_service(), self.device_id.clone(), info.clone());
                self.spawn(async move {
                    let result = service_call(service, auth, move |c| {
                        let (id, info) = (id.clone(), sent.clone());
                        Box::pin(async move { c.put_device(&id, &info).await })
                    })
                    .await;
                    Message::Devices(Msg::Told(generation, info, result))
                });
            }
            if self.devices.known && !self.devices.waiting && now >= self.devices.wait_after_ms {
                self.devices.waiting = true;
                let (service, auth, id) = (service.clone(), client.auth_for_service(), self.device_id.clone());
                self.spawn(async move { Message::Devices(Msg::Inbox(generation, wait_inbox(service, auth, id).await)) });
            }
        }
        if self.devices.menu.as_ref().is_some_and(|m| !m.outputs) && !self.devices.listing && now.saturating_sub(self.devices.listed_ms) >= LIST_MS {
            (self.devices.listing, self.devices.listed_ms) = (true, now);
            let (service, auth) = (service, client.auth_for_service());
            self.spawn(async move { Message::Devices(Msg::Listed(generation, service_call(service, auth, |c| Box::pin(async move { c.devices().await })).await)) });
        }
    }

    /// Takes this computer off the list.
    pub(super) fn leave_devices(&mut self) {
        let (Some(service), Some(client)) = (self.activity_client.clone(), self.server.clone()) else { return };
        let (auth, id) = (client.auth_for_service(), self.device_id.clone());
        self.spawn(async move {
            let _ = service_call(service, auth, move |c| {
                let id = id.clone();
                Box::pin(async move { c.remove_device(&id).await })
            })
            .await;
            Message::Devices(Msg::Ignore)
        });
    }

    /// The queue (or the one `song`) as it would be handed over, or why it cannot be.
    fn outgoing(&self, song: Option<&Song>) -> Result<Outgoing, &'static str> {
        if let Some(s) = song {
            if vizamba_storage::is_local(&s.id) {
                return Err("Music files on this computer cannot move to another device.");
            }
            return Ok(Outgoing { songs: vec![handed(s)], index: 0, position_ms: 0, playing: true, left_behind: 0 });
        }
        let mut current = self.queue.current().ok_or("Nothing is playing here.")?;
        // A queue that has played to its end goes over from the start of its last song.
        let mut position_ms = if self.finished { 0 } else { (self.position.max(0.0) * 1000.0) as u64 };
        let mut playing = self.shows_pause();
        // In the pause between songs the ended one is behind us.
        if self.waiting.is_some() {
            if let Some(next) = self.queue.peek_next(true) {
                (current, position_ms, playing) = (next, 0, !self.paused);
            }
        }
        // Music files stay on this computer: only the server's songs can go.
        let songs: Vec<(u64, DeviceSong)> = self
            .queue
            .order()
            .into_iter()
            .filter_map(|entry| {
                let m = self.queue.meta(entry)?;
                let id = m.server_id()?.to_string();
                let duration = self.library.as_ref().and_then(|l| l.song(&id)).and_then(|s| s.duration).unwrap_or(0);
                let clean = |t: &str| t.chars().filter(|c| !c.is_control()).take(300).collect::<String>();
                Some((entry, DeviceSong { id, title: clean(&m.title), artist: clean(m.artist.as_deref().unwrap_or("")), album: clean(m.album.as_deref().unwrap_or("")), duration, cover_art: m.cover_art.clone(), suffix: m.suffix.clone() }))
            })
            .collect();
        let at = songs.iter().position(|(entry, _)| *entry == current).ok_or("Music files on this computer cannot move to another device.")?;
        let window = act::handoff_window(songs.len(), at);
        let index = at - window.start;
        let left_behind = self.queue.order().len() - window.len();
        Ok(Outgoing { songs: songs[window].iter().map(|(_, s)| s.clone()).collect(), index, position_ms, playing, left_behind })
    }

    /// Leaves `command` for the device `to` and reports with `done`.
    fn leave_for(&mut self, to: String, command: DeviceCommand, done: fn(u64, String, Result<bool, String>) -> Msg) {
        let (Some(service), Some(client)) = (self.activity_client.clone(), self.server.clone()) else { return };
        let name = self.devices.list.iter().find(|d| d.id == to).map(|d| shown_name(&d.name, d.kind)).unwrap_or_else(|| i18n::tr("Your other device").to_string());
        let (auth, generation) = (client.auth_for_service(), self.devices.generation);
        self.spawn(async move {
            let result = service_call(service, auth, move |c| {
                let (to, command) = (to.clone(), command.clone());
                Box::pin(async move { c.send_command(&to, &command).await })
            })
            .await;
            Message::Devices(done(generation, name, result))
        });
    }

    fn send_music(&mut self, to: String, song: Option<&Song>) {
        match self.outgoing(song) {
            Ok(o) => {
                self.devices.sending = Sending {
                    left_behind: o.left_behind,
                    phone: self.devices.list.iter().any(|d| d.id == to && d.kind == DeviceKind::Phone),
                    one: song.map(|s| s.title.clone()),
                };
                let command = DeviceCommand::Play { from: self.device_id.clone(), songs: o.songs, index: o.index, position_ms: o.position_ms, playing: o.playing };
                self.leave_for(to, command, Msg::Sent);
            }
            Err(why) => self.notify(i18n::tr(why)),
        }
    }

    /// Another device sent its music: it replaces the queue and goes on from where it was.
    fn take_music(&mut self, from: &str, songs: Vec<DeviceSong>, index: usize, position_ms: u64, playing: bool) {
        let start = songs.iter().take(index).filter_map(as_song).count();
        let songs: Vec<Song> = songs.iter().filter_map(|s| self.library.as_ref().and_then(|l| l.song(&s.id)).cloned().or_else(|| as_song(s))).collect();
        if songs.is_empty() {
            return;
        }
        // What was asked for with "Play here" plays, even when it was paused there; and a party's DJ may be followed again.
        let playing = playing || self.devices.asked.as_ref().is_some_and(|(id, _, _)| id == from);
        self.devices.asked = None;
        self.handed_over = false;
        let name = self.devices.list.iter().find(|d| d.id == from).map(|d| shown_name(&d.name, d.kind)).unwrap_or_else(|| i18n::tr("Your other device").to_string());
        // What was here can come back.
        let before = (!self.queue.entries().is_empty()).then(|| Box::new((self.session_snapshot(), self.shows_pause())));
        // The song starts where the other device was.
        self.start_at = Some((position_ms, playing));
        self.play_songs_now(songs, start, None);
        self.start_at = None;
        let words = i18n::trf("{} sent its music here.", &[name]);
        match before {
            Some(before) => self.notify_undo(words, UndoAction::Handover(before)),
            None => self.notify(words),
        }
    }

    /// Undo of a hand-over: the queue that was here, where it was, playing or paused as it was.
    pub(super) fn undo_handover(&mut self, snapshot: vizamba_storage::model::QueueSnapshot, playing: bool) {
        let mut queue = Queue::from_snapshot(&snapshot);
        queue.keep_ids_after(&self.queue);
        self.queue = queue;
        self.apply_known_loudness();
        self.request_covers();
        match self.queue.current() {
            Some(id) => {
                self.start_at = Some((snapshot.position_ms, playing));
                self.play_entry(id);
                self.start_at = None;
            }
            None => {
                if let Some(p) = &self.player {
                    p.set_paused(true);
                }
                self.paused = true;
            }
        }
    }

    pub(super) fn devices_update(&mut self, msg: Msg) {
        match msg {
            Msg::Open => {
                self.devices.menu = match self.devices.menu {
                    Some(_) => None,
                    None => Some(Menu { at: None, song: None, outputs: false }),
                };
                self.devices.listed_ms = 0;
                self.cast_look_now();
                self.bar_more = None;
            }
            Msg::OpenOutputs => {
                self.song_menu = None;
                self.devices.menu = Some(Menu { at: Some(self.cursor), song: None, outputs: true });
                // What is there is looked at now.
                self.output_asked_ms = 0;
                self.look_for_output();
            }
            Msg::OpenFor(song) => {
                self.song_menu = None;
                self.devices.menu = Some(Menu { at: Some(self.cursor), song: Some(song), outputs: false });
                self.devices.listed_ms = 0;
            }
            Msg::Close => self.devices.menu = None,
            Msg::Checked(g, result) if g == self.devices.generation => {
                self.devices.checking = false;
                match result {
                    Ok(yes) => (self.devices.supported, self.devices.old) = (yes, !yes),
                    Err(e) => self.devices.error = e,
                }
            }
            Msg::Told(g, info, result) if g == self.devices.generation => {
                self.devices.telling = false;
                match result {
                    Ok(()) => (self.devices.told, self.devices.known) = (Some(info), true),
                    Err(e) => {
                        // The service may have changed under us: what it carries is asked again.
                        (self.devices.known, self.devices.supported, self.devices.checked_ms) = (false, false, now_ms());
                        self.devices.error = e;
                    }
                }
            }
            Msg::Inbox(g, result) if g == self.devices.generation => {
                self.devices.waiting = false;
                if let Ok((_, Some(list))) = &result {
                    self.devices.list = list.iter().filter(|d| d.id != self.device_id).cloned().collect();
                }
                match result.map(|(command, _)| command) {
                    Ok(Some(_)) if !self.show_devices => {}
                    Ok(Some(DeviceCommand::Play { from, songs, index, position_ms, playing })) => self.take_music(&from, songs, index, position_ms, playing),
                    Ok(Some(DeviceCommand::Pull { from })) => self.send_music(from, None),
                    Ok(None) => {}
                    Err(_) => {
                        // The service may have restarted and forgotten the device: tell it again, then ask again.
                        (self.devices.known, self.devices.told_ms) = (false, 0);
                        self.devices.wait_after_ms = now_ms() + RETRY_MS;
                    }
                }
            }
            Msg::Listed(g, result) if g == self.devices.generation => {
                (self.devices.listing, self.devices.listed) = (false, true);
                match result {
                    Ok(list) => {
                        self.devices.list = list.into_iter().filter(|d| d.id != self.device_id).collect();
                        self.devices.error.clear();
                    }
                    Err(e) => {
                        self.devices.list.clear();
                        self.devices.error = e;
                    }
                }
            }
            Msg::PlayThere(to) => {
                let song = self.devices.menu.take().and_then(|m| m.song);
                self.send_music(to, song.as_deref());
            }
            Msg::PlayHere(from) => {
                self.devices.menu = None;
                // Noted now: the answer may arrive before the word that the question did.
                self.devices.asked = self.devices.list.iter().find(|d| d.id == from).map(|d| (d.id.clone(), shown_name(&d.name, d.kind), now_ms()));
                let command = DeviceCommand::Pull { from: self.device_id.clone() };
                self.leave_for(from, command, Msg::Asked);
            }
            Msg::Sent(g, name, result) if g == self.devices.generation => match result {
                Ok(true) => {
                    let sent = std::mem::take(&mut self.devices.sending);
                    let mut words = match &sent.one {
                        // One song was sent: the music here goes on.
                        Some(title) => i18n::trf("Sent “{}” to {}.", &[title.clone(), name]),
                        None => {
                            // The music moved: it stops here, and a party's DJ does not start it again.
                            if let (Some(p), false) = (&self.player, self.paused || self.finished) {
                                p.set_paused(true);
                                self.paused = true;
                            }
                            self.handed_over = true;
                            i18n::trf("Sent your music to {}.", &[name])
                        }
                    };
                    if sent.phone {
                        words = format!("{words} {}", i18n::tr("If it does not start, open Vizamba there."));
                    }
                    if sent.left_behind > 0 {
                        words = format!("{words} {}", i18n::trf("{} songs stayed here (music files, or over 200).", &[sent.left_behind.to_string()]));
                    }
                    self.notify(words);
                }
                Ok(false) => self.notify(i18n::trf("{} is not there any more.", &[name])),
                Err(e) => self.notify(i18n::trf("Could not reach your other device: {}", &[e])),
            },
            Msg::Asked(g, name, result) if g == self.devices.generation => match result {
                Ok(true) => {
                    if self.devices.asked.is_some() {
                        self.notify(i18n::trf("Asked {} for its music.", &[name]));
                    }
                }
                Ok(false) => {
                    self.devices.asked = None;
                    self.notify(i18n::trf("{} is not there any more.", &[name]));
                }
                Err(e) => {
                    self.devices.asked = None;
                    self.notify(i18n::trf("Could not reach your other device: {}", &[e]));
                }
            },
            Msg::ToggleShow => {
                self.show_devices = !self.show_devices;
                if !self.show_devices {
                    self.leave_devices();
                }
                // What was on its way for the old choice is dropped.
                let d = &mut self.devices;
                d.generation += 1;
                (d.told, d.told_ms, d.telling, d.known, d.waiting, d.wait_after_ms, d.checking, d.listing) = (None, 0, false, false, false, 0, false, false);
                d.asked = None;
            }
            Msg::Name(name) => self.device_name = name.chars().filter(|c| !c.is_control()).take(NAME_MAX).collect(),
            Msg::Checked(..) | Msg::Told(..) | Msg::Inbox(..) | Msg::Listed(..) | Msg::Sent(..) | Msg::Asked(..) | Msg::Ignore => {}
        }
    }

    /// The devices button of the player bar (not there while a file of this device plays: it cannot move).
    pub(super) fn devices_button<'a>(&'a self) -> Element<'a, Message> {
        let open = self.devices.menu.as_ref().is_some_and(Menu::is_from_bar);
        // While a speaker or screen plays, the button says so: its own icon in the accent, and the player's name.
        let (glyph, on, words) = match self.cast_button_tip() {
            Some(words) => (ph::SCREENCAST, true, words),
            None => (ph::DEVICES, open, i18n::tr("Play on another device").to_string()),
        };
        probe::probe(
            tip(icon_button(glyph, icon_size::M).style(self.bar_look(ghost_button(if on || open { self.accent } else { pal().text_secondary }, pal().text_primary))).on_press(Message::Devices(Msg::Open)), &words),
            &self.devices.anchor,
        )
        .into()
    }

    /// The list of outputs, at the song menu's place: every output there is, a check on the one in use; a press sends
    /// Vizamba's sound there. The one the system plays to says so, and choosing it follows the system again.
    fn output_view(&self, at: Point) -> Element<'_, Message> {
        let title = i18n::tr("Sound output");
        let inner = size::DEVICES_W - 2.0 * space::M;
        let shown = fit(&title.to_uppercase(), inner * size::LABEL_ROOM, ty::CAPTION);
        let header = container(cut_tip(&title.to_uppercase(), &shown, clip::clip(label(&shown)))).height(Length::Fixed(size::OPTIONS_HEADER_H)).align_y(Alignment::Center);
        let here: Vec<_> = self.prefs.outputs.iter().filter(|(id, _)| self.outputs_here.contains(*id)).collect();
        let note = |words: String, width: f32| self.popover_note(words, width, size::TARGET + space::XS);
        let (body, body_h): (Element<'_, Message>, f32) = if here.is_empty() {
            note(i18n::tr("Looking for your outputs…").to_string(), inner)
        } else {
            let words_w = inner - 2.0 * icon_size::M - 2.0 * space::S - 2.0 * space::S;
            let mut list = column![].spacing(0.0);
            for (id, o) in &here {
                let current = self.output_id.as_ref() == Some(*id);
                let system = self.output_system.as_ref() == Some(*id);
                let name = fit(&o.name, words_w, ty::BODY);
                let mut words = column![cut_tip(&o.name, &name, clip::clip(text(name.clone()).size(ty::BODY).wrapping(iced::widget::text::Wrapping::None)))].spacing(space::XXS);
                if system {
                    words = words.push(text(i18n::tr("System’s choice")).size(ty::CAPTION).color(pal().text_secondary));
                }
                let check: Element<'_, Message> = if current { icon(ph::CHECK, icon_size::M).color(self.accent).into() } else { Space::new().width(Length::Fixed(icon_size::M)).into() };
                let inside = row![icon(output_glyph(o.kind), icon_size::M).color(if current { self.accent } else { pal().text_secondary }), container(words).width(Length::Fill), check].spacing(space::S).align_y(Alignment::Center);
                list = list.push(button(container(inside).height(Length::Fill).align_y(Alignment::Center)).width(Length::Fill).height(Length::Fixed(size::QUEUE_ROW_H)).padding([0.0, space::S]).style(row_button(self.accent, current)).on_press(Message::PickOutput((*id).clone())));
            }
            let h = here.len().min(size::DEVICE_ROWS_SHOWN) as f32 * size::QUEUE_ROW_H;
            let list = themed_scroll(list, self.accent).height(Length::Fixed(h));
            let (words, words_h) = note(i18n::tr("Only Vizamba’s sound moves. The system keeps its own choice.").to_string(), inner - 2.0 * space::S - icon_size::M);
            let words: Element<'_, Message> = container(words).padding(iced::Padding { left: space::S + icon_size::M + space::S, ..iced::Padding::ZERO }).into();
            (column![list, words].spacing(space::XS).into(), h + words_h + space::XS)
        };
        let card_h = 2.0 * space::M + size::OPTIONS_HEADER_H + space::S + body_h;
        let card = container(column![header, body].spacing(space::S)).width(Length::Fixed(size::DEVICES_W)).height(Length::Fixed(card_h)).padding(space::M).style(|_| card_style());
        let card: Element<'_, Message> = mouse_area(self.appear_sized(card.into(), Length::Fixed(size::DEVICES_W), Length::Fixed(card_h))).on_press(Message::Noop).on_right_press(Message::Noop).interaction(mouse::Interaction::Idle).into();
        self.popover(Rectangle::new(at, Size::new(1.0, 1.0)), card, size::DEVICES_W, card_h, Message::Devices(Msg::Close))
    }

    pub(super) fn devices_view(&self) -> Element<'_, Message> {
        let Some(menu) = &self.devices.menu else { return Space::new().into() };
        if let (true, Some(at)) = (menu.outputs, menu.at) {
            return self.output_view(at);
        }
        let title = match &menu.song {
            Some(s) => i18n::trf("Play “{}” on", &[s.title.clone()]),
            None => i18n::tr("Play on another device").to_string(),
        };
        let inner = size::DEVICES_W - 2.0 * space::M;
        // (A tracked upper-case label is wider than its letters: room is left for that.)
        let shown = fit(&title.to_uppercase(), inner * size::LABEL_ROOM, ty::CAPTION);
        let header = container(cut_tip(&title.to_uppercase(), &shown, clip::clip(label(&shown)))).height(Length::Fixed(size::OPTIONS_HEADER_H)).align_y(Alignment::Center);
        let note = |words: String, width: f32| self.popover_note(words, width, size::TARGET + space::XS);
        let own = self.can_use_devices() || menu.song.is_some();
        let (own_body, own_h): (Element<'_, Message>, f32) = if !own {
            (Space::new().into(), 0.0)
        } else if !self.devices.error.is_empty() && self.devices.list.is_empty() {
            note(i18n::trf("The activity service could not be used: {}", std::slice::from_ref(&self.devices.error)), inner)
        } else if !self.devices.listed && self.devices.list.is_empty() {
            note(i18n::tr("Looking for your devices…").to_string(), inner)
        } else if self.devices.list.is_empty() {
            note(i18n::tr("No other device is here. Open Vizamba on your phone, signed in as you.").to_string(), inner)
        } else {
            // Why nothing can go over, said once above the list.
            let why = if menu.song.is_some() { None } else { self.outgoing(None).err() };
            let sendable = why.is_none();
            let mut list = column![].spacing(0.0);
            for d in &self.devices.list {
                let name = shown_name(&d.name, d.kind);
                let now = match &d.now {
                    Some(n) if n.playing => format!("{} — {}", n.title, n.artist),
                    Some(n) => i18n::trf("Paused: {}", std::slice::from_ref(&n.title)),
                    None => i18n::tr("Nothing playing").to_string(),
                };
                let words_w = inner - icon_size::M - space::S;
                let (name_shown, now_shown) = (fit(&name, words_w, ty::BODY), fit(&now, words_w, ty::CAPTION));
                let one = |words: &str, size_px: f32| text(words.to_string()).size(size_px).wrapping(iced::widget::text::Wrapping::None);
                let who = row![
                    container(icon(kind_icon(d.kind), icon_size::M).color(pal().text_secondary)).width(Length::Fixed(icon_size::M)),
                    column![
                        cut_tip(&name, &name_shown, clip::clip(one(&name_shown, ty::BODY))),
                        cut_tip(&now, &now_shown, clip::clip(one(&now_shown, ty::CAPTION).color(pal().text_secondary))),
                    ]
                    .spacing(space::XXS),
                ]
                .spacing(space::S)
                .align_y(Alignment::Center);
                let there = Self::gate(text_button(i18n::tr("PLAY THERE"), self.accent, false).on_press_maybe(sendable.then(|| Message::Devices(Msg::PlayThere(d.id.clone())))), sendable);
                // The buttons start under the name.
                let mut buttons = row![Space::new().width(Length::Fixed(icon_size::M + space::S - space::XS)), there].spacing(space::XS);
                // (A hidden device can send, but nothing can be sent back to it.)
                if menu.song.is_none() && self.show_devices && d.now.as_ref().is_some_and(|n| n.movable) {
                    buttons = buttons.push(text_button(i18n::tr("PLAY HERE"), self.accent, false).on_press(Message::Devices(Msg::PlayHere(d.id.clone()))));
                }
                list = list.push(container(column![who, buttons].spacing(space::XS)).height(Length::Fixed(size::DEVICE_ROW_H)).align_y(Alignment::Center));
            }
            let h = self.devices.list.len() as f32 * size::DEVICE_ROW_H;
            match why {
                Some(why) => {
                    let (words, words_h) = note(i18n::tr(why).to_string(), inner);
                    (column![words, list].spacing(space::XS).into(), h + words_h + space::XS)
                }
                None => (list.into(), h),
            }
        };
        // With casting there are two sections, each under a small title, in one list that scrolls after a few rows.
        let casting = menu.song.is_none();
        let (body, body_h): (Element<'_, Message>, f32) = if casting {
            let section = |words: &str| -> Element<'_, Message> {
                let shown = fit(&words.to_uppercase(), inner * size::LABEL_ROOM, ty::CAPTION);
                container(cut_tip(&words.to_uppercase(), &shown, clip::clip(label(&shown)))).height(Length::Fixed(size::OPTIONS_HEADER_H)).align_y(Alignment::Center).into()
            };
            let (cast_body, cast_h) = self.cast_rows(inner);
            let mut parts = column![].spacing(space::XS);
            let mut total = 0.0;
            if own {
                parts = parts.push(section(i18n::tr("Your devices"))).push(own_body);
                total += size::OPTIONS_HEADER_H + space::XS + own_h;
            }
            if own {
                total += space::XS;
            }
            parts = parts.push(section(i18n::tr("Speakers and screens"))).push(cast_body);
            total += size::OPTIONS_HEADER_H + space::XS + cast_h;
            let shown = total.min(size::DEVICE_ROWS_SHOWN as f32 * size::DEVICE_ROW_H);
            (themed_scroll(parts, self.accent).height(Length::Fixed(shown)).into(), shown)
        } else {
            let shown = own_h.min(size::DEVICE_ROWS_SHOWN as f32 * size::DEVICE_ROW_H);
            (themed_scroll(own_body, self.accent).height(Length::Fixed(shown)).into(), shown)
        };
        let card_h = 2.0 * space::M + size::OPTIONS_HEADER_H + space::S + body_h;
        let card = container(column![header, body].spacing(space::S)).width(Length::Fixed(size::DEVICES_W)).height(Length::Fixed(card_h)).padding(space::M).style(|_| card_style());
        let card: Element<'_, Message> = mouse_area(self.appear_sized(card.into(), Length::Fixed(size::DEVICES_W), Length::Fixed(card_h))).on_press(Message::Noop).on_right_press(Message::Noop).interaction(mouse::Interaction::Idle).into();
        let anchor = match menu.at {
            Some(at) => Rectangle::new(at, Size::new(1.0, 1.0)),
            None => {
                // Under the button, or under the three dots when the button sits in the bar's overflow.
                let seen = if self.bar_hidden.get() & barplan::DEVICES != 0 { self.bar_dots.get() } else { self.devices.anchor.get() };
                let x = if i18n::is_rtl() { self.window.width - seen.x - seen.width } else { seen.x };
                Rectangle::new(Point::new(x, seen.y - self.chrome()), seen.size())
            }
        };
        self.popover(anchor, card, size::DEVICES_W, card_h, Message::Devices(Msg::Close))
    }

    /// The rows of the "Your devices" group in Settings > Server.
    pub(super) fn device_rows(&self) -> Vec<Element<'_, Message>> {
        let title = i18n::tr("Show this device to my other devices");
        let why = if !self.has_service() {
            Some(i18n::tr("Needs a server and the Activity service: set its address in Settings > Online."))
        } else if self.devices.old {
            Some(i18n::tr("The Activity service needs version 0.4.0 or newer for this."))
        } else {
            None
        };
        if let Some(why) = why {
            let switch = toggler(self.show_devices).size(size::SWITCH).style(switch_style(self.accent));
            return vec![self.setting_faded_row(title, why, switch)];
        }
        let note = i18n::tr("Move the music between your computer and your phone. Sends this device’s name and the song it plays to your Activity service, also with Online activity off; only your account sees it.");
        let mut rows = vec![self.setting_switch_row(title, note, self.show_devices, Message::Devices(Msg::ToggleShow))];
        if self.show_devices {
            let name = self.field(
                Field::DeviceName,
                text_input(i18n::tr("Computer"), &self.device_name)
                    .on_input(|n| Message::Devices(Msg::Name(n)))
                    .padding(field_padding())
                    .size(ty::BODY)
                    .line_height(field_line())
                    .style(input_style(self.accent))
                    .width(Length::Fixed(size::DEVICE_NAME_W)),
            );
            rows.push(self.setting_row(i18n::tr("Name of this device"), i18n::tr("What your other devices call it."), name));
        }
        rows
    }
}

#[cfg(test)]
mod menu_tests {
    use super::*;

    #[test]
    fn a_local_song_closes_the_bars_devices_list_but_not_the_output_list() {
        let bar = Menu { at: None, song: None, outputs: false };
        assert!(bar.is_stale(true));
        assert!(!bar.is_stale(false));
        let outputs = Menu { at: Some(Point::ORIGIN), song: None, outputs: true };
        assert!(!outputs.is_stale(true));
        assert!(!outputs.is_stale(false));
    }
}
