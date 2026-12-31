use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use vizamba_audio::live::Feed;
use iced::widget::{column, row};
use vizamba_core::radio::{self, Station};

use super::*;

/// The station that is on: its place in the queue, and what is shared with the task that fetches it.
struct Live {
    entry: u64,
    name: String,
    station_id: String,
    stop: Arc<AtomicBool>,
    /// The latest title line the stream sent (written by the fetching task).
    title: Arc<Mutex<Option<String>>>,
    /// The title line the queue entry shows now.
    shown: Option<String>,
    /// Keeps the engine's feed alive until the station is let go.
    _feed: Arc<Feed>,
}

#[derive(Default)]
pub(super) struct Radio {
    /// The server's stations; `None` until they have been asked for.
    stations: Option<Vec<Station>>,
    asking: bool,
    /// Why the last asking failed, in words.
    problem: Option<String>,
    /// The server the stations are of: another server means another list.
    server: String,
    live: Option<Live>,
}

#[derive(Debug, Clone)]
pub(super) enum Msg {
    /// The page was opened (or the user pressed reload).
    Load(bool),
    Loaded(String, Result<Vec<Station>, String>),
    Play(Box<Station>),
    /// A station's stream ended: the entry it played in, and how.
    Ended(u64, Result<(), String>),
}

fn up(m: Msg) -> Message {
    Message::Radio(m)
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// What is said where a station's own name is not: the artist line of a station with no title line.
fn kind_words() -> String {
    i18n::tr("Internet radio").to_string()
}

impl App {
    /// Is the station on the one playing now? (Its entry is the current one: no seeking, no length.)
    pub(super) fn radio_live(&self) -> bool {
        self.radio.live.as_ref().is_some_and(|l| self.queue.current() == Some(l.entry))
    }

    /// Is this queue entry a station? Such an entry is not a song: nothing is measured, looked up or counted for it.
    pub(super) fn is_radio_entry(&self, id: u64) -> bool {
        self.radio.live.as_ref().is_some_and(|l| l.entry == id)
    }

    /// Open the page: ask for the stations when they are not known for this server.
    pub(super) fn radio_opened(&mut self) {
        if self.server.is_some() && (self.radio.stations.is_none() || self.radio.server != self.server_url) {
            self.radio_update(Msg::Load(false));
        }
    }

    pub(super) fn radio_update(&mut self, m: Msg) {
        match m {
            Msg::Load(again) => {
                let Some(client) = self.server.clone() else { return };
                if self.radio.asking && !again {
                    return;
                }
                self.radio.asking = true;
                self.radio.problem = None;
                let url = self.server_url.clone();
                self.spawn(async move { up(Msg::Loaded(url, client.radio_stations().await.map_err(|e| e.to_string()))) });
            }
            Msg::Loaded(url, result) => {
                self.radio.asking = false;
                if url != self.server_url {
                    return;
                }
                self.radio.server = url;
                match result {
                    Ok(list) => {
                        self.radio.stations = Some(list);
                        self.radio.problem = None;
                    }
                    Err(e) => {
                        self.radio.stations = None;
                        self.radio.problem = Some(e);
                    }
                }
            }
            Msg::Play(station) => self.radio_play(*station),
            Msg::Ended(entry, result) => {
                let Some(live) = self.radio.live.as_ref().filter(|l| l.entry == entry) else { return };
                // A station the user left is not news; one that stopped by itself is.
                if !live.stop.load(Ordering::Acquire) {
                    let name = live.name.clone();
                    match result {
                        Err(e) => self.notify_error(i18n::trf("“{}” stopped: {}", &[name, e.clone()]), &e),
                        Ok(()) => self.notify(i18n::trf("“{}” stopped sending.", &[name])),
                    }
                }
                self.radio.live = None;
            }
        }
    }

    /// Play a station: it replaces the queue like any play (the notice offers UNDO), and the stream is fetched into a feed the
    /// engine plays.
    fn radio_play(&mut self, station: Station) {
        // A party plays one thing for everyone: a station cannot be sent to the others.
        if self.follows_dj() {
            self.notify(i18n::tr("The DJ controls the music. Leave the party to play your own."));
            return;
        }
        if self.party.is_some() {
            self.notify(i18n::tr("Leave the party to listen to the radio."));
            return;
        }
        self.radio_stop();
        let feed = Arc::new(vizamba_audio::live::open());
        let (stop, title) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(None)));
        self.close_play_choice();
        self.play_source = None;
        let before = self.replaced_queue();
        self.queue.clear();
        let entry = self.queue.add_song(feed.path(), Meta { title: station.name.clone(), artist: Some(kind_words()), album: None, id: None, suffix: None, cover_art: None });
        self.radio.live = Some(Live { entry, name: station.name.clone(), station_id: station.id.clone(), stop: stop.clone(), title: title.clone(), shown: None, _feed: feed.clone() });
        let (url, fetching) = (station.stream_url.clone(), (feed, stop, title));
        self.spawn(async move {
            let (feed, stop, title) = fetching;
            let ended = radio::pump(&url, &feed, &stop, move |t| *lock(&title) = Some(t)).await.map_err(|e| e.to_string());
            up(Msg::Ended(entry, ended))
        });
        self.qscroll = 0.0;
        self.play_entry(entry);
        self.say_queue_replaced(before);
    }

    /// Let the station go: its stream is dropped.
    fn radio_stop(&mut self) {
        if let Some(live) = self.radio.live.take() {
            live.stop.store(true, Ordering::Release);
        }
    }

    /// Every tick: let go of a station nobody listens to any more, and show the title line the stream sends.
    pub(super) fn radio_step(&mut self) {
        let Some(live) = &self.radio.live else { return };
        if self.queue.current() != Some(live.entry) || self.queue.get(live.entry).is_none() {
            self.radio_stop();
            return;
        }
        let latest = lock(&live.title).clone();
        if latest == live.shown {
            return;
        }
        let (entry, name) = (live.entry, live.name.clone());
        if let Some(live) = &mut self.radio.live {
            live.shown = latest.clone();
        }
        // "Artist - Title" is what a station writes; without a title line, or while it sends none (an advert), the station's name.
        let (title, artist, album) = match latest.as_deref().and_then(radio::now_playing) {
            Some(n) => (n.title, Some(n.artist.unwrap_or_else(|| name.clone())), Some(name)),
            None => (name, Some(kind_words()), None),
        };
        if let Some(m) = self.queue.meta_mut(entry) {
            m.title = title.clone();
            m.artist = artist.clone();
            m.album = album.clone();
        }
        if let Some(media) = &mut self.media {
            media.set_track(&title, artist.as_deref(), album.as_deref(), None, None);
        }
    }

    pub(super) fn radio_page(&self) -> Element<'_, Message> {
        let reload = |label: String| text_button(label, self.accent, false).on_press(up(Msg::Load(true)));
        if self.server.is_none() {
            return self.empty_state(ph::BROADCAST, i18n::tr("Radio needs a server"), i18n::tr("Your radio stations are kept on your music server."), self.empty_way(i18n::tr("CONNECT A SERVER"), Message::OpenServerSettings));
        }
        if let Some(problem) = &self.radio.problem {
            let line = i18n::trf("Your server did not give the stations: {}", &[problem.clone()]);
            return self.empty_state(ph::BROADCAST, i18n::tr("Could not read the stations"), &line, Some(reload(i18n::tr("TRY AGAIN").to_string()).into()));
        }
        let Some(stations) = &self.radio.stations else {
            return self.page_note(i18n::tr("Looking for your stations…").to_string());
        };
        if stations.is_empty() {
            return self.empty_state(
                ph::BROADCAST,
                i18n::tr("No radio stations"),
                i18n::tr("Add stations on your server (in Navidrome, under Radios), then reload this page."),
                Some(reload(i18n::tr("RELOAD").to_string()).into()),
            );
        }
        let head = row![self.page_note(count(stations.len(), "station")), Space::new().width(Length::Fill), self.header_action(ph::ARROW_CLOCKWISE, i18n::tr("Reload the stations"), Some(up(Msg::Load(true))))].align_y(Alignment::Center);
        // The station on air is the box on top; it is not in the list again.
        let live = self.radio.live.as_ref().filter(|_| self.radio_live());
        let mut list = column![].spacing(space::XS);
        for s in stations.iter().filter(|s| live.is_none_or(|l| l.station_id != s.id)) {
            list = list.push(self.station_card(s));
        }
        let list = column![].push(live.map(|l| self.station_on_air(l))).push(list).spacing(space::M);
        column![head, Space::new().height(Length::Fixed(space::M)), list].into()
    }

    /// The station that is on: a name box in the accent with what it plays, LIVE and the player's own pause.
    fn station_on_air(&self, live: &Live) -> Element<'_, Message> {
        let w = self.page_content_width();
        let inks = namebox::cover_inks(Some(self.accent));
        let now = live.shown.as_deref().and_then(radio::now_playing).map(|n| match n.artist {
            Some(artist) => format!("{} · {artist}", n.title),
            None => n.title,
        });
        let now = now.unwrap_or_else(|| i18n::tr("On air").to_string());
        let word = i18n::tr("LIVE");
        let word_w = drawn_width(word, ty::CAPTION, body_bold());
        let room = (w - space::M - icon_size::L - space::M - space::S - word_w - space::XS - size::TARGET - space::XS).max(space::XXL);
        let px = if bp::of(w) == bp::Width::Compact { ty::SUBTITLE } else { ty::TITLE };
        let line = |whole: &str, px: f32, font: iced::Font| {
            let shown = fit_measured(whole, room, |t| drawn_width(t, px, font));
            cut_tip(whole, &shown, clip::clip(text(shown.clone()).size(px).font(font).color(inks.words).wrapping(iced::widget::text::Wrapping::None)))
        };
        let names = container(column![line(&live.name, px, title_font()), line(&now, ty::BODY, body_font())]).width(Length::Fixed(room));
        let playing = self.button_shows_pause();
        let pause = tip(
            icon_button_of(Self::turning_icon(if playing { ph::PAUSE } else { ph::PLAY }, icon_size::L)).style(box_button(inks.words, false)).on_press(Message::TogglePause),
            if playing { i18n::tr("Pause") } else { i18n::tr("Play") },
        );
        let end = row![text(word).size(ty::CAPTION).font(body_bold()).color(inks.words), pause].spacing(space::XS).align_y(Alignment::Center);
        let inside = row![icon(ph::BROADCAST, icon_size::L).color(inks.words), Space::new().width(Length::Fixed(space::M)), names, Space::new().width(Length::Fill), end].align_y(Alignment::Center);
        let high = ui::theme::namebox::WIDE_H;
        let inside = container(inside).width(Length::Fixed(w)).height(Length::Fixed(high)).align_y(Alignment::Center).padding(Padding { left: space::M, right: space::XS, ..Padding::ZERO });
        namebox::still_box(inks, Color::WHITE, cover_radius(high).into(), inside)
    }

    /// One station: its tile, its name and where it comes from. A press plays it.
    fn station_card(&self, s: &Station) -> Element<'_, Message> {
        let room = (self.page_content_width() - 2.0 * space::XS - size::SONG_COVER - 2.0 * space::S).max(space::XXL);
        let line = |whole: &str, px: f32, colour: Color| {
            let shown = fit(whole, room, px);
            text(shown).size(px).color(colour).wrapping(iced::widget::text::Wrapping::None)
        };
        let names = column![line(&s.name, ty::BODY, pal().text_primary), line(&host_of(&s.stream_url), ty::CAPTION, pal().text_secondary)];
        self.song_card(SongCard {
            lead: vec![self.placeholder_cover(size::SONG_COVER, ph::BROADCAST), container(clip::clip(names)).width(Length::Fixed(room)).into()],
            lead_w: size::SONG_COVER + space::S + room,
            rest: Vec::new(),
            actions: None,
            actions_w: 0.0,
            words: i18n::trf("Play “{}”", &[s.name.clone()]),
            play: up(Msg::Play(Box::new(s.clone()))),
            wash: None,
            height: size::SONG_CARD_H,
        })
    }
}

/// Where a stream comes from, for the line under a station's name: its host, without the scheme, login or path.
fn host_of(address: &str) -> String {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    host.rsplit('@').next().unwrap_or_default().to_string()
}

#[cfg(test)]
mod tests {
    use super::host_of;

    #[test]
    fn a_stations_host_is_shown_without_the_rest_of_its_address() {
        assert_eq!(host_of("http://stream.example:8000/live.mp3?x=1"), "stream.example:8000");
        assert_eq!(host_of("https://user:secret@radio.example/a"), "radio.example", "a login in an address is never shown");
        assert_eq!(host_of("radio.example/live"), "radio.example");
        assert_eq!(host_of(""), "");
    }
}
