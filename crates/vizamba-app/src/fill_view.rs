use std::sync::atomic::{AtomicU64, Ordering};

use iced::widget::{column, row};
use vizamba_core::filling::{self, Control, Next, Policy, Stage};

use super::*;

/// A run that is going.
#[derive(Debug, Clone, Copy)]
pub(super) struct Run {
    pub stage: Stage,
    /// What the run was agreed to be about.
    artists: bool,
    songs: bool,
    pub done: usize,
    pub total: usize,
}

/// The question waiting for an answer, with what it is about and how its switches stand.
#[derive(Debug, Clone)]
pub(super) struct Ask {
    stage: Stage,
    artists: Vec<filling::Artist>,
    songs: Vec<filling::Song>,
    /// Server question: save the server's lyrics too. Internet question: ask Wikipedia and TheAudioDB.
    first: bool,
    /// Internet question: ask LRCLIB.
    lrclib: bool,
    /// "Don't ask again".
    quiet: bool,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Switch {
    First,
    Lrclib,
    Quiet,
    /// Takes "Don't ask again" back off.
    NoQuiet,
}

#[derive(Debug, Clone)]
pub(super) enum Msg {
    Flip(Switch),
    Get,
    NotNow,
    Progress(u64, usize, usize, Option<String>),
    Ended(u64, Stage, filling::Done),
    /// What the server left empty, and the songs still without timed lyrics (counted away from the window).
    Counted(Vec<filling::Artist>, Vec<filling::Song>),
    /// A run to the internet that was going when the program closed.
    Resume(Vec<filling::Artist>, Vec<filling::Song>),
    /// GET NOW in Settings.
    Now,
    Stop,
    ServerPolicy(u8),
    WebPolicy(u8),
    LyricsAhead,
}

/// What the filling needs to remember while the program runs.
#[derive(Default)]
pub(super) struct Filling {
    pub run: Option<Run>,
    pub ask: Option<Ask>,
    /// Goes up to end the run that is going.
    generation: Arc<AtomicU64>,
    /// Artists lacking a biography or a picture, as last counted.
    pub empty: usize,
    resumed: bool,
    /// GET NOW was pressed: the internet is offered for all that is missing, also what was asked about before.
    by_hand: bool,
}

fn now() -> i64 {
    now_ms() as i64
}

impl App {
    fn fill_dirs(&self) -> filling::Dirs {
        filling::Dirs { artists: self.artist_dir.clone(), server_lyrics: self.server_lyrics_dir.clone(), online_lyrics: self.online_lyrics_dir.clone(), removed: self.online_lyrics_dir.clone() }
    }

    fn fill_artists(&self) -> Vec<filling::Artist> {
        let Some(lib) = &self.library else { return Vec::new() };
        lib.artists.iter().map(|a| filling::Artist { id: a.id.clone(), name: a.name.clone(), cover: a.cover_art.clone(), albums: lib.albums_of_artist(&a.id).iter().map(|x| x.name.clone()).collect() }).collect()
    }

    fn fill_songs(&self) -> Vec<filling::Song> {
        let Some(lib) = &self.library else { return Vec::new() };
        lib.songs.iter().map(|s| filling::Song { id: s.id.clone(), title: s.title.clone(), artist: s.artist.clone().unwrap_or_default(), album: s.album.clone(), duration: s.duration }).collect()
    }

    pub(super) fn count_empty(&mut self) {
        self.filling.empty = filling::lacking(&self.artist_dir, &self.fill_artists()).len();
    }

    /// Ends the run that is going, if one is.
    fn end_run(&mut self) {
        self.filling.generation.fetch_add(1, Ordering::SeqCst);
        self.filling.run = None;
    }

    /// Leaving the server: nothing goes on, nothing waits.
    pub(super) fn fill_leave(&mut self) {
        self.end_run();
        self.filling.ask = None;
        self.filling.resumed = false;
        self.fill_running = 0;
    }

    fn start_fill(&mut self, stage: Stage, artists: Vec<filling::Artist>, songs: Vec<filling::Song>) {
        let Some(client) = self.server.clone() else { return };
        if artists.is_empty() && songs.is_empty() {
            return;
        }
        self.end_run();
        let generation = self.filling.generation.load(Ordering::SeqCst);
        let total = artists.len() + songs.len();
        self.filling.run = Some(Run { stage, artists: !artists.is_empty(), songs: !songs.is_empty(), done: 0, total });
        // Noted, so that it goes on after a restart.
        self.fill_running = if stage == Stage::Server { 1 } else { 2 };
        self.fill_parts = u8::from(!artists.is_empty()) | (u8::from(!songs.is_empty()) << 1);
        let job = filling::Job { stage, artists, songs, wikipedia: self.online_wikipedia, audiodb: self.online_audiodb, lrclib: self.online_lrclib, languages: online_cache::user_languages() };
        let (dirs, current, tx) = (self.fill_dirs(), self.filling.generation.clone(), self.jobs.clone());
        runtime().spawn(async move {
            let control = move || if current.load(Ordering::SeqCst) == generation { Control::Go } else { Control::Stop };
            let progress = {
                let tx = tx.clone();
                move |done, total, artist| {
                    let _ = tx.send(Message::Fill(Msg::Progress(generation, done, total, artist)));
                }
            };
            let end = filling::run(client, dirs, job, control, progress).await;
            let _ = tx.send(Message::Fill(Msg::Ended(generation, stage, end)));
        });
    }

    /// A sync brought the library: ask about what is empty, fill it, or leave it, as chosen.
    pub(super) fn fill_after_sync(&mut self) {
        if self.filling.run.is_some() || self.filling.ask.is_some() || self.server.is_none() {
            return;
        }
        let policy = Policy::from_number(self.fill_server);
        // Not right after the first connect: the question waits for the next start. What was set to Always still runs.
        if self.fill_held && policy != Policy::Always {
            return;
        }
        self.fill_later = false;
        let empty = filling::without_biography(&self.artist_dir, &self.fill_artists(), false, now());
        let unasked = filling::any_unasked(&self.artist_dir, &empty, Stage::Server);
        self.count_empty();
        match filling::after_sync(policy, self.lyrics_ahead, empty.len(), unasked) {
            Next::Ask => self.filling.ask = Some(Ask { stage: Stage::Server, artists: empty, songs: self.fill_songs(), first: self.lyrics_ahead, lrclib: false, quiet: false }),
            Next::Run => {
                let artists = if policy == Policy::Always { empty } else { Vec::new() };
                let songs = if self.lyrics_ahead { self.fill_songs() } else { Vec::new() };
                self.start_fill(Stage::Server, artists, songs);
            }
            Next::Nothing => self.fill_after_server(),
        }
    }

    /// After the server was asked: counts what is still missing (reading many files, so away from the window).
    fn fill_after_server(&mut self) {
        let (artists, songs) = (self.fill_artists(), if self.lyrics_ahead { self.fill_songs() } else { Vec::new() });
        let (dirs, by_hand) = (self.fill_dirs(), self.filling.by_hand);
        self.spawn(async move {
            tokio::task::spawn_blocking(move || {
                let empty = if by_hand { filling::lacking(&dirs.artists, &artists) } else { filling::still_empty(&dirs.artists, &artists, now()) };
                let untimed = filling::untimed(&dirs, &songs, now());
                Message::Fill(Msg::Counted(empty, untimed))
            })
            .await
            .unwrap_or(Message::Noop)
        });
    }

    /// A sync has just brought the library: a run left over from last time goes on, else what is empty is looked at.
    pub(super) fn fill_synced(&mut self) {
        if !self.filling.resumed && self.fill_running != 0 {
            self.fill_resume();
        } else {
            self.filling.resumed = true;
            self.fill_after_sync();
        }
    }

    /// Goes on with a run the program was closed in the middle of, once the library and the server are there.
    pub(super) fn fill_resume(&mut self) {
        if self.filling.resumed || self.server.is_none() || self.library.is_none() || self.syncing {
            return;
        }
        self.filling.resumed = true;
        match self.fill_running {
            1 => {
                // Only what that run was about: artists that were declined are not taken up by a run for lyrics.
                let artists = if self.fill_parts & 1 != 0 { filling::without_biography(&self.artist_dir, &self.fill_artists(), false, now()) } else { Vec::new() };
                let songs = if self.lyrics_ahead { self.fill_songs() } else { Vec::new() };
                if artists.is_empty() && songs.is_empty() {
                    self.fill_running = 0;
                }
                self.start_fill(Stage::Server, artists, songs);
            }
            // Approved already: it goes on without asking again.
            2 => self.resume_web(),
            // Owed since a first connect: a start that syncs nothing asks too.
            _ if self.fill_later => self.fill_after_sync(),
            _ => {}
        }
    }

    /// Starts the internet run again over what was agreed (`fill_parts`), with the lookups that are switched on now.
    fn resume_web(&mut self) {
        let artists = if self.fill_parts & 1 != 0 { self.fill_artists() } else { Vec::new() };
        let songs = if self.fill_parts & 2 != 0 && self.lyrics_ahead { self.fill_songs() } else { Vec::new() };
        let dirs = self.fill_dirs();
        self.fill_running = 0;
        self.spawn(async move {
            tokio::task::spawn_blocking(move || {
                let empty = filling::still_empty(&dirs.artists, &artists, now());
                let untimed = filling::untimed(&dirs, &songs, now());
                Message::Fill(Msg::Resume(empty, untimed))
            })
            .await
            .unwrap_or(Message::Noop)
        });
    }

    fn run_web(&mut self, artists: Vec<filling::Artist>, songs: Vec<filling::Song>) {
        let artists = if self.online_wikipedia || self.online_audiodb { artists } else { Vec::new() };
        let songs = if self.online_lrclib { songs } else { Vec::new() };
        self.start_fill(Stage::Web, artists, songs);
    }

    /// A lookup was switched off or on while the internet is being asked: the run goes on with what is on now, or ends.
    pub(super) fn fill_sources_changed(&mut self) {
        if self.filling.run.is_some_and(|r| r.stage == Stage::Web) {
            self.end_run();
            self.resume_web();
        }
    }

    pub(super) fn fill_update(&mut self, msg: Msg) {
        match msg {
            Msg::Flip(which) => {
                if let Some(ask) = &mut self.filling.ask {
                    match which {
                        Switch::First => ask.first = !ask.first,
                        Switch::Lrclib => ask.lrclib = !ask.lrclib,
                        Switch::Quiet => ask.quiet = !ask.quiet,
                        Switch::NoQuiet => ask.quiet = false,
                    }
                }
            }
            Msg::Get => {
                let Some(ask) = self.filling.ask.take() else { return };
                filling::mark_asked(&self.artist_dir, &ask.artists, ask.stage);
                match ask.stage {
                    Stage::Server => {
                        if ask.quiet {
                            self.fill_server = Policy::Always.number();
                        }
                        self.lyrics_ahead = ask.first;
                        let songs = if ask.first { ask.songs } else { Vec::new() };
                        self.start_fill(Stage::Server, ask.artists, songs);
                    }
                    Stage::Web => {
                        // A yes switches on the lookups it names; they can be switched off again in the same place.
                        if ask.first && !ask.artists.is_empty() {
                            (self.online_wikipedia, self.online_audiodb) = (true, true);
                        }
                        if ask.lrclib && !ask.songs.is_empty() {
                            self.online_lrclib = true;
                        }
                        if ask.quiet {
                            self.fill_web = Policy::Always.number();
                        }
                        self.fill_quiet_songs = ask.songs.len();
                        let artists = if ask.first { ask.artists } else { Vec::new() };
                        let songs = if ask.lrclib { ask.songs } else { Vec::new() };
                        self.start_fill(Stage::Web, artists, songs);
                    }
                }
            }
            Msg::NotNow => {
                let Some(ask) = self.filling.ask.take() else { return };
                filling::mark_asked(&self.artist_dir, &ask.artists, ask.stage);
                match ask.stage {
                    Stage::Server => {
                        if ask.quiet {
                            self.fill_server = Policy::Never.number();
                        }
                        // Lyrics ahead that were already switched on go on.
                        if self.lyrics_ahead {
                            let songs = self.fill_songs();
                            self.start_fill(Stage::Server, Vec::new(), songs);
                        }
                    }
                    Stage::Web => {
                        if ask.quiet {
                            self.fill_web = Policy::Never.number();
                        }
                        self.fill_quiet_songs = ask.songs.len();
                    }
                }
            }
            Msg::Progress(generation, done, total, artist) => {
                if generation != self.filling.generation.load(Ordering::SeqCst) {
                    return;
                }
                if let Some(run) = &mut self.filling.run {
                    (run.done, run.total) = (done, total);
                }
                if let Some(id) = artist {
                    self.forget_artist_picture(&id);
                    if self.artist_page.as_ref().is_some_and(|p| p.id == id) {
                        self.load_artist_info(&id);
                    }
                }
            }
            Msg::Ended(generation, stage, end) => {
                if generation != self.filling.generation.load(Ordering::SeqCst) || end.stopped {
                    return;
                }
                self.filling.run = None;
                self.count_empty();
                match end.failed {
                    // Left noted as running: it goes on at the next start.
                    Some(why) => self.notify_error(i18n::tr("Filling in stopped: the other side could not be reached. It goes on at the next start."), why),
                    None => {
                        self.fill_running = 0;
                        if stage == Stage::Web {
                            self.filling.by_hand = false;
                        }
                        if stage == Stage::Server {
                            self.fill_after_server();
                        } else {
                            self.notify(i18n::tr("Finished filling in what was missing."));
                        }
                    }
                }
            }
            Msg::Counted(artists, songs) => {
                if self.filling.run.is_some() || self.filling.ask.is_some() {
                    return;
                }
                let by_hand = std::mem::take(&mut self.filling.by_hand);
                let unasked = by_hand || filling::any_unasked(&self.artist_dir, &artists, Stage::Web) || songs.len() > self.fill_quiet_songs;
                let mut policy = Policy::from_number(self.fill_web);
                if by_hand && policy == Policy::Never {
                    // Asked for by hand: it is offered all the same.
                    policy = Policy::Ask;
                }
                if by_hand && artists.is_empty() && songs.is_empty() {
                    self.notify(i18n::tr("Nothing is missing."));
                }
                match filling::after_server(policy, artists.len(), songs.len(), unasked) {
                    Next::Ask => {
                        let (first, lrclib) = (!artists.is_empty(), !songs.is_empty());
                        self.filling.ask = Some(Ask { stage: Stage::Web, artists, songs, first, lrclib, quiet: false });
                    }
                    Next::Run => self.run_web(artists, songs),
                    Next::Nothing => {}
                }
            }
            Msg::Resume(artists, songs) => self.run_web(artists, songs),
            Msg::Now => {
                self.filling.ask = None;
                self.filling.by_hand = true;
                let artists = filling::lacking(&self.artist_dir, &self.fill_artists());
                let songs = if self.lyrics_ahead { self.fill_songs() } else { Vec::new() };
                self.start_fill(Stage::Server, artists, songs);
            }
            Msg::Stop => {
                self.filling.by_hand = false;
                self.end_run();
                self.fill_running = 0;
                self.count_empty();
            }
            Msg::ServerPolicy(n) => self.fill_server = n,
            Msg::WebPolicy(n) => self.fill_web = n,
            Msg::LyricsAhead => {
                self.lyrics_ahead = !self.lyrics_ahead;
                // A run that is going takes the songs up or lets them go; what it does about artists goes on.
                match self.filling.run {
                    Some(run) if run.stage == Stage::Server => {
                        let artists = if run.artists { filling::without_biography(&self.artist_dir, &self.fill_artists(), false, now()) } else { Vec::new() };
                        let songs = if self.lyrics_ahead { self.fill_songs() } else { Vec::new() };
                        self.end_run();
                        self.fill_running = 0;
                        self.start_fill(Stage::Server, artists, songs);
                    }
                    Some(run) => {
                        if run.songs != self.lyrics_ahead {
                            self.end_run();
                            self.fill_parts = u8::from(run.artists) | (u8::from(self.lyrics_ahead) << 1);
                            self.resume_web();
                        }
                    }
                    None if self.lyrics_ahead => {
                        let songs = self.fill_songs();
                        self.start_fill(Stage::Server, Vec::new(), songs);
                    }
                    None => {}
                }
            }
        }
    }

    /// The question, in a box like the one about avoided songs.
    pub(super) fn fill_box(&self, width: f32) -> Option<Element<'_, Message>> {
        let ask = self.filling.ask.as_ref()?;
        let switch = |words: &str, detail: Option<&str>, on: bool, which: Switch| -> Element<'_, Message> { self.box_switch(words, detail, on, Message::Fill(Msg::Flip(which))) };
        let mut col = column![].spacing(space::S);
        match ask.stage {
            Stage::Server => {
                let words = if ask.artists.len() == 1 { i18n::tr("1 artist has no biography saved here. Get it from your server?").to_string() } else { i18n::trf("{} artists have no biography saved here. Get them from your server?", &[ask.artists.len().to_string()]) };
                col = col.push(text(words).size(ty::BODY).wrapping(iced::widget::text::Wrapping::Word));
                col = col.push(switch(i18n::tr("Also save your server's lyrics for all songs"), None, ask.first, Switch::First));
            }
            Stage::Web => {
                let mut parts = Vec::new();
                if !ask.artists.is_empty() {
                    parts.push(i18n::trf("Artists still empty: {}.", &[ask.artists.len().to_string()]));
                }
                if !ask.songs.is_empty() {
                    parts.push(i18n::trf("Songs without timed lyrics: {}.", &[ask.songs.len().to_string()]));
                }
                col = col.push(text(parts.join(" ")).size(ty::BODY).wrapping(iced::widget::text::Wrapping::Word));
                if !ask.artists.is_empty() {
                    col = col.push(switch(i18n::tr("Ask Wikipedia and TheAudioDB"), Some(i18n::tr("Sends artists' names and switches these lookups on.")), ask.first, Switch::First));
                }
                if !ask.songs.is_empty() {
                    col = col.push(switch(i18n::tr("Ask LRCLIB"), Some(i18n::tr("Sends titles and artists and switches this lookup on.")), ask.lrclib, Switch::Lrclib));
                }
            }
        }
        col = col.push(switch(i18n::tr("Don't ask again"), None, ask.quiet, Switch::Quiet));
        col = col.push(text(i18n::tr("Settings > Online > Information lookups changes this.")).size(ty::CAPTION).color(pal().text_secondary));
        let nothing = ask.stage == Stage::Web && !(ask.first && !ask.artists.is_empty()) && !(ask.lrclib && !ask.songs.is_empty());
        col = col.push(
            container(row![primary_button(i18n::tr("GET"), self.accent).on_press_maybe((!nothing).then_some(Message::Fill(Msg::Get))), quiet_button(i18n::tr("NOT NOW"), self.accent).on_press(Message::Fill(Msg::NotNow))].spacing(space::XS).wrap())
                .width(Length::Fill)
                .align_x(Alignment::End),
        );
        Some(container(col).width(Length::Fixed(width)).padding(space::M).style(|_| card_style()).into())
    }

    /// The filling's rows on Settings > Online > Information lookups.
    pub(super) fn fill_rows(&self) -> Element<'_, Message> {
        let policies = || vec![i18n::tr("Ask").to_string(), i18n::tr("Always").to_string(), i18n::tr("Never").to_string()];
        let status: Element<'_, Message> = match self.filling.run {
            Some(run) => self.setting_row(
                i18n::tr("Filling now"),
                &i18n::trf("{} of {}", &[run.done.to_string(), run.total.to_string()]),
                text_button(i18n::tr("STOP"), self.accent, false).on_press(Message::Fill(Msg::Stop)),
            ),
            None => self.setting_row(
                i18n::tr("Empty artists"),
                &i18n::trf("Artists missing a biography or a picture: {}", &[self.filling.empty.to_string()]),
                text_button(i18n::tr("GET NOW"), self.accent, false).on_press_maybe((self.server.is_some() && (self.filling.empty > 0 || self.lyrics_ahead)).then_some(Message::Fill(Msg::Now))),
            ),
        };
        self.settings_group(i18n::tr("Filling in"), vec![
            self.choice_row(i18n::tr("Fill artists from your server"), i18n::tr("After a sync, for artists with nothing saved here."), policies(), self.fill_server.min(2) as usize, size::FILL_PICK_W, |n| Message::Fill(Msg::ServerPolicy(n as u8))),
            self.choice_row(i18n::tr("Then from the internet"), i18n::tr("For what the server leaves empty, from the lookups that are switched on."), policies(), self.fill_web.min(2) as usize, size::FILL_PICK_W, |n| Message::Fill(Msg::WebPolicy(n as u8))),
            self.setting_switch_row(i18n::tr("Save lyrics for all songs ahead"), i18n::tr("Your server's lyrics are saved on this computer, so they show at once. LRCLIB is asked as chosen above."), self.lyrics_ahead, Message::Fill(Msg::LyricsAhead)),
            status,
        ])
    }
}
