use super::*;
use iced::widget::{column, row};
use vizamba_core::partysync::{self as ps, Action, DjReport, PartySong, Report, Sample};
pub(super) use vizamba_core::partysync::Level;

type Service = Arc<tokio::sync::Mutex<vizamba_core::activity::ActivityClient>>;

/// After a failed wait for a party change, the next one waits this long.
const WAIT_RETRY_MS: u64 = 2_000;
/// The clock is measured again this often.
const CLOCK_EVERY_MS: u64 = 30_000;
/// The sync accuracy is written to the detailed log this often.
const LOG_EVERY_MS: u64 = 1_000;

#[derive(Debug, Clone)]
pub(super) enum Msg {
    /// Whether the service keeps a party's shared state (`None`: it could not be asked).
    Supported(Option<bool>),
    Clock(Vec<Sample>),
    Arrived(Box<Result<vizamba_core::activity::PartySync, String>>),
    Written(Result<(), String>),
    /// Open the Party widget.
    OpenParty,
    TogglePerms,
    ClosePerms,
    /// The DJ's choice for everyone, and for one person (`None`: like everyone).
    Everyone(usize),
    Person(String, usize),
    /// The DJ takes a suggestion: next (true) or at the end; turns it down; clears them all.
    Accept(String, bool),
    Reject(String),
    Clear,
    /// A listener takes their suggestion back.
    Withdraw(String),
    /// The DJ's Suggested list: all, or the first few.
    ShowAllSuggestions,
    /// The DJ's search in the queue, and a song from it added at the end.
    Search(String),
    SearchAdd(Box<Song>),
    /// A listener's song for the DJ: put in the DJ's queue, or suggested.
    AddToDj(Box<Song>),
    SuggestToDj(Box<Song>),
}

/// This app's own steady clock, in ms (never jumps when the system clock is set).
pub(super) fn mono_ms() -> i64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as i64
}

#[derive(Default)]
pub(super) struct PartyEngine {
    /// The service keeps the shared state (`None`: not asked yet).
    pub supported: Option<bool>,
    /// The service's spelling of this user's name (the client that signs in fills it).
    pub me: vizamba_core::activity::OwnName,
    asking: bool,
    /// Not asked again before this (after a failed question, or a refused write).
    ask_after_ms: u64,
    write_after_ms: u64,
    pub clock: ps::Clock,
    clock_ms: u64,
    measuring: bool,
    pub follower: ps::Follower,
    writer: ps::Writer,
    /// The party revision this app has seen.
    revision: u64,
    waiting: bool,
    wait_after_ms: u64,
    writing: bool,
    /// The song that follows on, as the DJ's state says (kept after the queue is replaced).
    next: Option<PartySong>,
    log_ms: u64,
    /// The last thing done to the player, for the log.
    pub last_action: String,
    /// The DJ's own: who may add, and the open suggestions (written into the state).
    pub permissions: ps::Permissions,
    pub suggestions: ps::Suggestions,
    /// As DJ: whispers up to this message were looked at already (`None`: not the DJ yet).
    seen_chat: Option<i64>,
    pub perms_open: bool,
    pub search: String,
    /// When this app became the DJ (by the service's clock, ms).
    dj_since_ms: u64,
    /// A listener's own open suggestions and level at the last look, to tell them what the DJ did.
    last_mine: Vec<String>,
    last_level: Option<ps::Level>,
    /// A listener's own queue from before the party, put back when it ends.
    pub saved_queue: Option<Box<vizamba_storage::model::QueueSnapshot>>,
    /// The DJ's suggestion list shows all, not only the first few.
    pub all_suggestions: bool,
}

/// Whispers sent this long before this app became the DJ still count (they were sent during the handover).
const HANDOVER_GRACE_MS: u64 = 60_000;

/// Now by the service's clock (the one messages are stamped with), or `None` before it was measured: this computer's
/// own clock may be minutes off.
fn service_now_ms(clock: &ps::Clock, mono: i64) -> Option<u64> {
    clock.known().then(|| clock.service(mono).max(0) as u64)
}

impl PartyEngine {
    /// Forgets the party's shared state, but not a queue of the listener's own that is waiting to come back.
    pub(super) fn forget_party(&mut self) {
        *self = PartyEngine { saved_queue: self.saved_queue.take(), ..Default::default() };
    }

    /// Keeps the listener's own queue the first time only, empty or not: what stands in the player later is the DJ's.
    fn keep_own(&mut self, own: vizamba_storage::model::QueueSnapshot) {
        if self.saved_queue.is_none() {
            self.saved_queue = Some(Box::new(own));
        }
    }

    /// What there is to put back when the party ends. Nothing for someone who joined with an empty queue: theirs is what
    /// plays by then.
    fn take_own(&mut self) -> Option<vizamba_storage::model::QueueSnapshot> {
        self.saved_queue.take().map(|q| *q).filter(|q| !q.entries.is_empty())
    }

    /// The listener is the DJ now, so what they play is theirs: an empty queue of before is forgotten.
    fn became_dj(&mut self) {
        if self.saved_queue.as_ref().is_some_and(|q| q.entries.is_empty()) {
            self.saved_queue = None;
        }
    }

    /// The party's state, when the DJ writes one: the shared engine is in charge.
    pub fn active(&self) -> bool {
        self.supported == Some(true) && self.follower.current().is_some()
    }
}

/// One wait for a party change, on a copy of the client so other calls go on meanwhile.
async fn wait_change(service: Service, auth: SessionAuth, after: u64) -> Result<vizamba_core::activity::PartySync, String> {
    let copy = {
        let mut c = service.lock().await;
        if !c.has_session() {
            service_sign_in(&mut c, &auth).await?;
        }
        c.clone()
    };
    copy.party_sync(after, vizamba_core::activity::PARTY_WAIT_SECS).await.map_err(|e| e.to_string())
}

async fn measure(service: Service, auth: SessionAuth, times: usize) -> Vec<Sample> {
    let copy = {
        let mut c = service.lock().await;
        if !c.has_session() && service_sign_in(&mut c, &auth).await.is_err() {
            return Vec::new();
        }
        c.clone()
    };
    let mut out = Vec::new();
    for _ in 0..times {
        if let Ok(s) = copy.service_time(mono_ms).await {
            out.push(s);
        }
    }
    out
}

/// A queue entry as the party hears of it: none for a song that is only on this device.
pub(super) fn party_song(meta: &queue::Meta, duration_ms: u64) -> Option<PartySong> {
    let id = meta.server_id()?.to_string();
    Some(PartySong { id, title: meta.title.clone(), artist: meta.artist.clone().unwrap_or_default(), album: meta.album.clone().unwrap_or_default(), duration_ms })
}

impl App {
    fn party_service(&self) -> Option<(Service, SessionAuth)> {
        let (service, client) = (self.activity_client.clone()?, self.server.as_ref()?);
        Some((service, client.auth_for_service()))
    }

    /// Every tick: keep the clock measured, wait for changes, and as DJ write the state, as member follow it.
    pub(super) fn party_engine_step(&mut self) {
        if self.party.is_none() {
            if self.party_engine.revision != 0 || self.party_engine.follower.current().is_some() || self.party_engine.saved_queue.is_some() {
                let supported = self.party_engine.supported;
                let saved = self.party_engine.take_own();
                self.party_engine = PartyEngine { supported, me: std::mem::take(&mut self.party_engine.me), ..Default::default() };
                // The listener's own queue comes back, paused, where it was.
                if let Some(snapshot) = saved {
                    self.undo_handover(snapshot, false);
                    self.notify_auto(i18n::tr("The party is over. Your own queue is back."));
                }
            }
            return;
        }
        let Some((service, auth)) = self.party_service() else { return };
        if self.party_engine.supported.is_none() {
            if !self.party_engine.asking && now_ms() >= self.party_engine.ask_after_ms {
                self.party_engine.asking = true;
                let s = service.clone();
                self.spawn(async move {
                    let c = s.lock().await.clone();
                    Message::PartySync(Msg::Supported(c.keeps_party_sync().await.ok()))
                });
            }
            return;
        }
        if self.party_engine.supported != Some(true) {
            return;
        }
        let now = now_ms();
        if !self.party_engine.measuring && (!self.party_engine.clock.known() || now.saturating_sub(self.party_engine.clock_ms) >= CLOCK_EVERY_MS) {
            self.party_engine.measuring = true;
            let times = if self.party_engine.clock.known() { 3 } else { 8 };
            let (s, a) = (service.clone(), auth.clone());
            self.spawn(async move { Message::PartySync(Msg::Clock(measure(s, a, times).await)) });
        }
        if !self.party_engine.waiting && now >= self.party_engine.wait_after_ms {
            self.party_engine.waiting = true;
            let after = self.party_engine.revision;
            let (s, a) = (service.clone(), auth.clone());
            self.spawn(async move { Message::PartySync(Msg::Arrived(Box::new(wait_change(s, a, after).await))) });
        }
        if !self.party_engine.clock.known() {
            return;
        }
        let service_now = self.party_engine.clock.service(mono_ms());
        let me = self.party_me();
        if self.party.as_ref().is_some_and(|p| p.leader == me) {
            self.party_engine.became_dj();
            let report = self.dj_report();
            if !self.party_engine.writing && now >= self.party_engine.write_after_ms {
                if let Some(state) = self.party_engine.writer.step(&me, service_now, &report) {
                    self.party_engine.writing = true;
                    self.party_call_with(service, auth, state);
                }
            }
            return;
        }
        if !self.party_engine.active() || self.handed_over {
            return;
        }
        let report = self.member_report();
        self.party_listener_news();
        // A party that holds nobody's player (sharing off, not confirmed lately) holds this one neither.
        if !self.follows_dj() {
            return;
        }
        let actions = self.party_engine.follower.step(service_now, &report);
        // The DJ's queue after the current song, kept up to date.
        if report.song.is_some() {
            self.party_driving = true;
            self.set_party_next();
            self.party_driving = false;
        }
        for a in actions {
            self.party_engine.last_action = format!("{a:?}").chars().take(60).collect();
            self.apply_party_action(a);
        }
        if self.prefs.detailed_log && now.saturating_sub(self.party_engine.log_ms) >= LOG_EVERY_MS {
            self.party_engine.log_ms = now;
            let song = self.party_engine.follower.current().and_then(|s| s.now.as_ref()).map(|a| a.song.id.clone()).unwrap_or_default();
            log::info!(
                target: "party",
                "sync t={service_now} song={song} offset_ms={} trip_ms={} paused_here={} last={}",
                self.party_engine.follower.last_offset.map_or("-".to_string(), |o| o.to_string()),
                self.party_engine.clock.best_trip().unwrap_or(-1),
                self.party_engine.follower.paused_here,
                self.party_engine.last_action
            );
        }
    }

    fn party_call_with(&mut self, service: Service, auth: SessionAuth, state: ps::SyncState) {
        self.spawn(async move {
            Message::PartySync(Msg::Written(service_call(service, auth, move |c| {
                let s = state.clone();
                Box::pin(async move { c.put_party_sync(&s).await })
            })
            .await))
        });
    }

    fn party_song_of(&self, id: u64) -> Option<PartySong> {
        let meta = self.queue.meta(id)?;
        let duration_ms = self.library.as_ref().and_then(|l| l.song(meta.server_id()?)).and_then(|s| s.duration).map_or(0, |d| d as u64 * 1000);
        party_song(meta, duration_ms)
    }

    /// What the DJ plays, for the state.
    fn dj_report(&self) -> DjReport {
        let current = self.queue.current();
        let mut song = current.and_then(|id| self.party_song_of(id));
        if let Some(s) = &mut song {
            if self.duration > 0.0 {
                s.duration_ms = (self.duration * 1000.0) as u64;
            }
        }
        let order = self.queue.order();
        let from = current.and_then(|c| order.iter().position(|x| *x == c)).map_or(order.len(), |i| i + 1);
        let next = order[from.min(order.len())..].iter().filter_map(|id| self.party_song_of(*id)).take(ps::NEXT_SHARED).collect();
        DjReport {
            local: current.is_some() && song.is_none(),
            song,
            position_ms: (self.position.max(0.0) * 1000.0) as i64,
            playing: self.shows_pause(),
            next,
            repeat: match self.queue.repeat {
                Repeat::Off => 0,
                Repeat::All => 1,
                Repeat::One => 2,
            },
            shuffle: self.queue.shuffle(),
            permissions: self.party_engine.permissions.clone(),
            suggestions: self.party_engine.suggestions.open.clone(),
            answers: self.party_engine.suggestions.answers.clone(),
        }
    }

    /// What this member's player does, for following.
    fn member_report(&self) -> Report {
        let current = self.queue.current();
        // An ended song is no song: when the DJ plays it again (Repeat One, a seek back) it is loaded again.
        let song = if self.finished { None } else { current.and_then(|id| self.queue.meta(id)).and_then(|m| m.server_id().map(str::to_string)) };
        // Only a song whose file has arrived whole is corrected: a seek into what is still arriving waits for the data (a
        // hole) or is refused.
        let whole = current.and_then(|id| self.queue.get(id)).is_some_and(|t| t.path.exists());
        let can_seek = whole && self.player.as_ref().is_none_or(|p| p.can_seek() || whole);
        Report { song, position_ms: (self.position.max(0.0) * 1000.0) as i64, playing: self.shows_pause(), can_seek }
    }

    fn apply_party_action(&mut self, a: Action) {
        self.party_driving = true;
        match a {
            Action::Load { song, start_ms, play } => {
                self.keep_own_queue();
                let full = self.library.as_ref().and_then(|l| l.song(&song.id)).cloned().or_else(|| {
                    serde_json::from_value(serde_json::json!({"id": song.id, "title": song.title, "artist": song.artist, "album": song.album, "duration": song.duration_ms / 1000})).ok()
                });
                if let Some(full) = full {
                    self.start_at = Some((start_ms, play));
                    self.update_inner(Message::PlaySong(Box::new(full)));
                    self.set_party_next();
                }
            }
            Action::Seek(ms) => {
                if let Some(p) = &self.player {
                    p.seek(Duration::from_millis(ms));
                    self.position = ms as f64 / 1000.0;
                    self.media_dirty = 3;
                }
            }
            Action::Play | Action::Pause => {
                let play = a == Action::Play;
                if let Some(p) = &self.player {
                    p.set_paused(!play);
                }
                self.paused = !play;
                self.finished = false;
                self.media_dirty = 3;
            }
            Action::Next(n) => {
                self.party_engine.next = n;
                self.set_party_next();
            }
        }
        self.party_driving = false;
    }

    /// The listener's own queue while a DJ's stands in for it. Not for a member who has become the DJ: what they play is
    /// theirs.
    pub(super) fn own_queue_held(&self) -> Option<&vizamba_storage::model::QueueSnapshot> {
        let dj = self.party.as_ref().is_some_and(|p| self.is_me(&p.leader));
        self.party_engine.saved_queue.as_deref().filter(|_| !dj)
    }

    /// What is written to disk as the queue: while a DJ's queue stands in for the listener's own, it is still their own.
    pub(super) fn kept_snapshot(&self) -> vizamba_storage::model::QueueSnapshot {
        self.own_queue_held().cloned().unwrap_or_else(|| self.session_snapshot())
    }

    /// The listener's own queue is kept, to come back when the party ends.
    fn keep_own_queue(&mut self) {
        if self.party_engine.saved_queue.is_none() {
            let own = self.session_snapshot();
            self.party_engine.keep_own(own);
        }
    }

    /// After the current song the queue holds the DJ's next songs (shown read only; the first is loaded ahead so it joins
    /// gaplessly). Only changed when they differ.
    fn set_party_next(&mut self) {
        let Some(current) = self.queue.current() else { return };
        let wanted: Vec<PartySong> = self.party_engine.follower.current().map(|s| s.next.clone()).unwrap_or_default();
        let after: Vec<u64> = self.queue.entries().iter().map(|t| t.id).filter(|id| *id != current).collect();
        let have: Vec<String> = after.iter().filter_map(|id| self.queue.meta(*id).and_then(|m| m.server_id().map(str::to_string))).collect();
        if have.len() == after.len() && have.iter().eq(wanted.iter().map(|w| &w.id)) {
            return;
        }
        // The listener's own queue is kept before the DJ's takes its place.
        self.keep_own_queue();
        for id in after {
            self.queue.remove(id);
        }
        for (k, n) in wanted.into_iter().enumerate() {
            let full = self.library.as_ref().and_then(|l| l.song(&n.id)).cloned();
            let meta = queue::Meta {
                title: n.title.clone(),
                artist: Some(n.artist.clone()),
                album: Some(n.album.clone()),
                id: Some(n.id.clone()),
                suffix: full.as_ref().and_then(|s| s.suffix.clone()),
                cover_art: full.as_ref().and_then(|s| s.cover_art.clone()),
            };
            let path = download::cache_path(&self.cache_dir, &n.id, meta.suffix.as_deref());
            let id = self.queue.add_song(path, meta);
            // Only the one that follows is fetched ahead; the rest are shown.
            if k == 0 {
                self.ensure_cached(id);
            }
        }
        self.preload_next();
    }

    pub(super) fn party_pause_here(&mut self) -> bool {
        if !self.party_engine.active() || !self.follows_dj() {
            return false;
        }
        let pause = !self.party_engine.follower.paused_here;
        let now = self.party_engine.clock.service(mono_ms());
        self.party_engine.follower.pause_here(pause, now);
        if pause {
            if let Some(p) = &self.player {
                p.set_paused(true);
            }
            self.paused = true;
        }
        true
    }

    pub(super) fn party_sync_update(&mut self, m: Msg) {
        match m {
            Msg::Supported(on) => {
                self.party_engine.asking = false;
                // A question that failed is asked again a little later (one network error must not cost the shared state).
                self.party_engine.supported = on;
                if on.is_none() {
                    self.party_engine.ask_after_ms = now_ms() + WAIT_RETRY_MS * 5;
                }
            }
            Msg::Clock(samples) => {
                self.party_engine.measuring = false;
                self.party_engine.clock_ms = now_ms();
                for s in samples {
                    self.party_engine.clock.add(s);
                }
            }
            Msg::Written(result) => {
                self.party_engine.writing = false;
                if result.is_err() {
                    // Written again a little later (a refused write is not sent every tick).
                    self.party_engine.writer.forget();
                    self.party_engine.write_after_ms = now_ms() + WAIT_RETRY_MS;
                }
            }
            Msg::Arrived(result) => {
                self.party_engine.waiting = false;
                match *result {
                    Ok(answer) => {
                        self.party_engine.revision = answer.revision;
                        self.party_heard_ms = now_ms();
                        if let Some(p) = answer.party {
                            // A new DJ: the one taking over carries on from the state as it is (no command to anyone's player).
                            let was_dj = self.party.as_ref().is_some_and(|old| self.is_me(&old.leader));
                            let dj = self.is_me(&p.leader);
                            if dj && !was_dj {
                                if let Some(s) = &answer.sync {
                                    let now = self.party_engine.clock.service(mono_ms());
                                    self.party_engine.writer.adopt(s, now);
                                    // Who may add and what was suggested carry over to the new DJ.
                                    self.party_engine.permissions = s.permissions.clone();
                                    self.party_engine.suggestions.adopt(s);
                                }
                            } else if !dj {
                                self.party_engine.writer.forget();
                            }
                            // Members or DJ changed: the party is asked for at once (that also tells the user who changed).
                            if self.party.as_ref().is_some_and(|old| old.leader != p.leader || old.members != p.members || old.old != p.old) {
                                self.party_ms = 0;
                            }
                        }
                        match answer.sync {
                            Some(s) => {
                                let was = self.party_engine.follower.current().is_some_and(|o| o.dj_local);
                                let now = s.dj_local;
                                if self.party_engine.follower.state(s) && now && !was && self.follows_dj() {
                                    self.notify_auto(i18n::tr("The DJ is playing a file only they have"));
                                }
                            }
                            // The party has no shared state (any more): its DJ's Vizamba is older; the DJ's presence is followed.
                            None => self.party_engine.follower = Default::default(),
                        }
                    }
                    Err(_) => self.party_engine.wait_after_ms = now_ms() + WAIT_RETRY_MS,
                }
            }
            _ => {}
        }
    }
}

/// The whisper ids a listener sends to the DJ: a plain song id is a suggestion (the same as "Suggest to someone").
const ADD_PREFIX: &str = "add:";
const DROP_PREFIX: &str = "drop:";

fn level_words() -> Vec<String> {
    [i18n::tr("Nothing"), i18n::tr("Suggest only"), i18n::tr("Add to queue")].map(str::to_string).to_vec()
}

fn level_of(i: usize) -> ps::Level {
    match i {
        0 => ps::Level::Nothing,
        2 => ps::Level::Add,
        _ => ps::Level::Suggest,
    }
}

fn index_of(l: ps::Level) -> usize {
    match l {
        ps::Level::Nothing => 0,
        ps::Level::Suggest => 1,
        ps::Level::Add => 2,
    }
}

impl App {
    /// In a party with the shared state, and its DJ.
    pub(super) fn party_dj(&self) -> bool {
        self.party_engine.supported == Some(true) && self.party.as_ref().is_some_and(|p| self.is_me(&p.leader) && p.members.len() > 1)
    }

    /// A listener following the shared state: what the DJ lets this person do.
    pub(super) fn party_level(&self) -> Option<ps::Level> {
        if !self.party_engine.active() || !self.follows_dj() {
            return None;
        }
        self.party_engine.follower.current().map(|s| s.permissions.of(&self.party_me()))
    }

    /// This listener's open suggestions, as the DJ's state lists them.
    fn my_suggestions(&self) -> Vec<&ps::Suggestion> {
        let me = self.party_me();
        self.party_engine.follower.current().map(|s| s.suggestions.iter().filter(|x| x.by.contains(&me)).collect()).unwrap_or_default()
    }

    fn party_song(&self, s: &Song) -> PartySong {
        PartySong { id: s.id.clone(), title: s.title.clone(), artist: s.artist.clone().unwrap_or_default(), album: s.album.clone().unwrap_or_default(), duration_ms: s.duration.map_or(0, |d| d as u64 * 1000) }
    }

    fn song_of_party(&self, p: &PartySong) -> Option<Song> {
        self.library.as_ref().and_then(|l| l.song(&p.id)).cloned().or_else(|| {
            serde_json::from_value(serde_json::json!({"id": p.id, "title": p.title, "artist": p.artist, "album": p.album, "duration": p.duration_ms / 1000})).ok()
        })
    }

    /// As DJ: the whispers that came since the last look are suggestions, songs to add and suggestions taken back.
    pub(super) fn party_collect(&mut self) {
        if !self.party_dj() {
            self.party_engine.seen_chat = None;
            return;
        }
        let newest = self.chat.iter().map(|m| m.id).max().unwrap_or(0);
        // What was said long before this person became the DJ is not a request to them; what came in the minute around the
        // handover is (it was sent to them as the new DJ).
        if self.party_engine.seen_chat.is_none() {
            // Until the service's clock is known nothing is read, so nothing is passed over either.
            let Some(now) = service_now_ms(&self.party_engine.clock, mono_ms()) else { return };
            self.party_engine.seen_chat = Some(0);
            self.party_engine.dj_since_ms = now;
        }
        let seen = self.party_engine.seen_chat.unwrap_or(0);
        let since = self.party_engine.dj_since_ms.saturating_sub(HANDOVER_GRACE_MS);
        let members: Vec<String> = self.party.as_ref().map(|p| p.members.clone()).unwrap_or_default();
        let fresh: Vec<_> = self
            .chat
            .iter()
            .filter(|m| m.id > seen && m.created_at_ms >= since && m.to.as_deref().is_some_and(|to| self.is_me(to)) && members.contains(&m.from))
            .filter_map(|m| m.song_id.clone().map(|id| (m.from.clone(), id, m.body.clone())))
            .collect();
        self.party_engine.seen_chat = Some(newest.max(seen));
        for (from, id, body) in fresh {
            let level = self.party_engine.permissions.of(&from);
            if let Some(song_id) = id.strip_prefix(DROP_PREFIX) {
                self.party_engine.suggestions.withdraw(&from, Some(song_id));
                continue;
            }
            if id.contains(':') && !id.starts_with(ADD_PREFIX) {
                continue; // an album, playlist or artist: not for the queue
            }
            let (wants_add, song_id) = match id.strip_prefix(ADD_PREFIX) {
                Some(s) => (true, s.to_string()),
                None => (false, id.clone()),
            };
            let (title, song, _) = self.suggestion_of(&song_id, &body);
            let song = song.map(|s| self.party_song(&s)).unwrap_or(PartySong { id: song_id.clone(), title, ..Default::default() });
            if wants_add && level == ps::Level::Add {
                if let Some(full) = self.song_of_party(&song) {
                    self.update_inner(Message::AddToQueue(Box::new(full)));
                    self.notify_auto(i18n::trf("{} added “{}” to the queue.", &[from.clone(), song.title.clone()]));
                }
            } else if level >= ps::Level::Suggest {
                self.party_engine.suggestions.add(&from, song);
            }
        }
        // Someone who left takes their suggestions with them.
        let gone: Vec<String> = self.party_engine.suggestions.open.iter().flat_map(|s| s.by.clone()).filter(|b| !members.contains(b)).collect();
        for g in gone {
            self.party_engine.suggestions.withdraw(&g, None);
        }
    }

    /// A whisper to the DJ carrying a song (`prefix` says what it asks for).
    fn whisper_dj(&mut self, song: &Song, prefix: &str, words: String, done: Option<String>) {
        let (Some(service), Some(client), Some(dj)) = (self.activity_client.clone(), self.server.clone(), self.party.as_ref().map(|p| p.leader.clone())) else { return };
        let id = format!("{prefix}{}", song.id);
        let auth = client.auth_for_service();
        self.chat_ms = 0;
        self.spawn(async move { Message::ChatSent(service_call(service, auth, move |c| { let (b, w, i) = (words.clone(), dj.clone(), id.clone()); Box::pin(async move { c.suggest(&b, &w, &i).await.map(|_| ()) }) }).await, done) });
    }

    pub(super) fn party_ui_update(&mut self, m: Msg) {
        match m {
            Msg::OpenParty => {
                // Full-screen lyrics would cover what is being opened.
                self.lyrics_full = false;
                if !(self.layout.has(Item::Chat) || self.dock_shows(Item::Chat)) {
                    self.update_inner(Message::ToggleChat);
                }
            }
            Msg::TogglePerms => self.party_engine.perms_open = !self.party_engine.perms_open,
            Msg::ClosePerms => self.party_engine.perms_open = false,
            Msg::Everyone(i) => {
                self.party_engine.permissions.everyone = level_of(i);
                self.prune_suggestions();
            }
            Msg::Person(name, i) => {
                // The first choice is "Like everyone".
                if i == 0 {
                    self.party_engine.permissions.people.remove(&name);
                } else {
                    self.party_engine.permissions.people.insert(name, level_of(i - 1));
                }
                self.prune_suggestions();
            }
            Msg::Accept(id, next) => {
                // Only taken off the list once the song can go in the queue.
                let song = self.party_engine.suggestions.open.iter().find(|s| s.song.id == id).and_then(|s| self.song_of_party(&s.song));
                match song {
                    Some(song) => {
                        self.party_engine.suggestions.answer(&id, true);
                        self.update_inner(if next { Message::PlayNext(Box::new(song)) } else { Message::AddToQueue(Box::new(song)) });
                    }
                    None => self.notify(i18n::tr("That song couldn't be added. It stays in the list.")),
                }
            }
            Msg::Reject(id) => {
                self.party_engine.suggestions.answer(&id, false);
            }
            Msg::Clear => {
                let before = std::mem::take(&mut self.party_engine.suggestions.open);
                for s in &before {
                    self.party_engine.suggestions.answers.push(ps::Answer { song: s.song.clone(), by: s.by.clone(), taken: false });
                }
                let n = self.party_engine.suggestions.answers.len();
                self.party_engine.suggestions.answers.drain(..n.saturating_sub(ps::ANSWERS_KEPT));
                self.notify_undo(i18n::trf("Cleared {} suggestions.", &[before.len().to_string()]), UndoAction::PartySuggestions(before));
            }
            Msg::ShowAllSuggestions => self.party_engine.all_suggestions = !self.party_engine.all_suggestions,
            Msg::Withdraw(id) => {
                if let Some(song) = self.my_suggestions().iter().find(|s| s.song.id == id).and_then(|s| self.song_of_party(&s.song)) {
                    let words = format!("↩ {}", song.title);
                    self.whisper_dj(&song, DROP_PREFIX, words, Some(i18n::trf("Took back “{}”.", &[song.title.clone()])));
                }
            }
            Msg::Search(text) => self.party_engine.search = text,
            Msg::SearchAdd(song) => {
                self.party_engine.search.clear();
                self.update_inner(Message::AddToQueue(song));
            }
            Msg::AddToDj(song) => match self.party_level() {
                Some(ps::Level::Add) => {
                    let words = format!("➕ {} · {}", song.title, song.artist.clone().unwrap_or_default());
                    let dj = self.party.as_ref().map(|p| p.leader.clone()).unwrap_or_default();
                    // Said as sent: the DJ's app adds it (or, when the DJ has changed their mind, takes it as a suggestion).
                    self.whisper_dj(&song, ADD_PREFIX, words, Some(i18n::trf("Sent “{}” to {}.", &[song.title.clone(), dj])));
                }
                Some(ps::Level::Suggest) => self.party_ui_update(Msg::SuggestToDj(song)),
                _ => self.notify(i18n::tr("The DJ isn't taking songs from the party now.")),
            },
            Msg::SuggestToDj(song) => {
                if self.party_level() == Some(ps::Level::Nothing) {
                    self.notify(i18n::tr("The DJ isn't taking songs from the party now."));
                } else if self.my_suggestions().len() >= ps::SUGGEST_MAX && !self.my_suggestions().iter().any(|s| s.song.id == song.id) {
                    self.notify(i18n::trf("You have {} open suggestions. Wait for the DJ, or take one back in the queue.", &[ps::SUGGEST_MAX.to_string()]));
                } else if let Some(dj) = self.party.as_ref().map(|p| p.leader.clone()) {
                    self.suggest_song(&song, &dj);
                }
            }
            other => self.party_sync_update(other),
        }
    }

    // ---------------------------------------------------------------- views

    /// Whether the player bar has the party's strip: a party with someone else in it.
    pub(super) fn has_party_strip(&self) -> bool {
        self.party.as_ref().is_some_and(|p| p.members.len() > 1)
    }

    pub(super) fn party_strip(&self, bar_w: f32) -> Option<Element<'_, Message>> {
        let party = self.party.as_ref().filter(|_| self.has_party_strip())?;
        let accent = self.accent;
        let n = party.members.len();
        let narrow = bp::of(bar_w) == bp::Width::Compact;
        let words = if self.is_me(&party.leader) {
            i18n::trf("You're the DJ · {} listening", &[(n - 1).to_string()])
        } else if self.party_engine.follower.current().is_some_and(|s| s.dj_local) {
            i18n::tr("The DJ is playing a file only they have").to_string()
        } else if self.party_engine.follower.paused_here {
            i18n::trf("Paused here · Play rejoins {}", &[party.leader.clone()])
        } else {
            i18n::trf("Party · {} listening · DJ: {}", &[n.to_string(), party.leader.clone()])
        };
        let room = (bar_w - 2.0 * space::M - icon_size::S - space::XS - 2.0 * space::XS).max(0.0);
        let said: Element<'_, Message> = if narrow {
            text(n.to_string()).size(ty::CAPTION).font(body_bold()).color(accent).into()
        } else {
            let shown = fit(&words, room, ty::CAPTION);
            cut_tip(&words, &shown, text(shown.clone()).size(ty::CAPTION).font(body_bold()).color(accent).wrapping(iced::widget::text::Wrapping::None))
        };
        let left = tip(
            button(row![icon(ph::USERS_THREE, icon_size::S).color(accent), said].spacing(space::XS).align_y(Alignment::Center))
                .height(Length::Fixed(size::PARTY_STRIP_H))
                .padding([0.0, space::XS])
                .style(ghost_button(accent, accent))
                .on_press(Message::PartySync(Msg::OpenParty)),
            &if narrow { words.clone() } else { i18n::tr("Open the Party widget").to_string() },
        );
        Some(
            container(row![left, Space::new().width(Length::Fill)].align_y(Alignment::Center))
                .width(Length::Fill)
                .height(Length::Fixed(size::PARTY_STRIP_H))
                // The words' own wash reaches `space.xs` further left; their icon stays `space.m` from the edge.
                .padding(Padding { left: space::M - space::XS, right: space::M, ..Padding::ZERO })
                .style(move |_| container::Style { background: Some(Background::Color(alpha(accent, tint::CURRENT))), ..Default::default() })
                .into(),
        )
    }

    /// The DJ's "Who may add" button for the Party widget's header.
    pub(super) fn party_perms_button(&self) -> Option<Element<'_, Message>> {
        self.party_dj().then(|| {
            tip(
                icon_button(ph::USER_GEAR, icon_size::S).style(ghost_button(if self.party_engine.perms_open { self.accent } else { pal().text_secondary }, pal().text_primary)).on_press(Message::PartySync(Msg::TogglePerms)),
                i18n::tr("Who may add to your queue"),
            )
        })
    }

    /// The "Who may add" popover, under its button in the Party widget's header.
    pub(super) fn party_perms_view(&self) -> Option<Element<'_, Message>> {
        if !self.party_engine.perms_open || !self.party_dj() {
            return None;
        }
        let r = self.panel_inner(Item::Chat)?;
        let t = size::TARGET;
        // The button sits left of the permissions button at the header's right end.
        let anchor = Rectangle::new(Point::new(r.x + r.width - space::M - 2.0 * t - space::XS, r.y + space::L), Size::new(t, t));
        // One width for every row's drop-down, so they stand in a column.
        let pick_w = pick_width(level_words().into_iter().chain([i18n::tr("Like everyone").to_string()]), size::PERMS_PICK_W);
        let pick = |words: Vec<String>, chosen: usize, on: Box<dyn Fn(usize) -> Message>| -> Element<'_, Message> {
            let options: Vec<prefs_view::Opt> = words.into_iter().enumerate().map(|(i, w)| prefs_view::Opt(i, w)).collect();
            let selected = options.get(chosen).cloned();
            iced::widget::pick_list(options, selected, move |o: prefs_view::Opt| on(o.0))
                .text_size(ty::BODY)
                .width(Length::Fixed(pick_w))
                .padding(pick_padding())
                .style(pick_style(self.accent))
                .menu_style(pick_menu_style(self.accent))
                .into()
        };
        fn line<'a>(name: Element<'a, Message>, control: Element<'a, Message>) -> Element<'a, Message> {
            container(row![container(name).width(Length::Fill), control].spacing(space::S).align_y(Alignment::Center)).height(Length::Fixed(size::SETTING_ROW_H)).align_y(Alignment::Center).into()
        }
        let perms = &self.party_engine.permissions;
        let mut rows = column![line(text(i18n::tr("Everyone")).size(ty::BODY).into(), pick(level_words(), index_of(perms.everyone), Box::new(|i| Message::PartySync(Msg::Everyone(i)))))].spacing(space::XXS);
        let mut people = 0;
        for name in self.party.iter().flat_map(|p| p.members.clone()).filter(|m| !self.is_me(m)) {
            let mut words = vec![i18n::tr("Like everyone").to_string()];
            words.extend(level_words());
            let chosen = perms.people.get(&name).map_or(0, |l| index_of(*l) + 1);
            let shown = fit(&name, size::PERMS_W - 2.0 * space::M - pick_w - space::S - size::AVATAR_CHAT - space::XS, ty::BODY);
            let who = row![self.avatar_view(&name, size::AVATAR_CHAT), cut_tip(&name, &shown, text(shown.clone()).size(ty::BODY).wrapping(iced::widget::text::Wrapping::None))].spacing(space::XS).align_y(Alignment::Center);
            let n2 = name.clone();
            rows = rows.push(line(who.into(), pick(words, chosen, Box::new(move |i| Message::PartySync(Msg::Person(n2.clone(), i))))));
            people += 1;
        }
        let note = text(i18n::tr("Suggestions wait in your queue for you to take or turn down; songs added go straight to its end.")).size(ty::CAPTION).color(pal().text_secondary).width(Length::Fill);
        let header = container(row![label(i18n::tr("Who may add")), Space::new().width(Length::Fill), tip(icon_button(ph::X, icon_size::S).style(ghost_button(pal().text_secondary, pal().text_primary)).on_press(Message::PartySync(Msg::ClosePerms)), i18n::tr("Close"))].align_y(Alignment::Center))
            .height(Length::Fixed(size::OPTIONS_HEADER_H))
            .align_y(Alignment::Center);
        // The note wraps: as many lines as its words need at this width.
        let note_w = size::PERMS_W - 2.0 * space::M;
        let note_lines = (i18n::tr("Suggestions wait in your queue for you to take or turn down; songs added go straight to its end.").chars().map(em_of).sum::<f32>() * ty::CAPTION / note_w).ceil().max(1.0) + 1.0;
        let h = size::OPTIONS_HEADER_H + (1 + people) as f32 * (size::SETTING_ROW_H + space::XXS) + 2.0 * space::S + note_lines * size::CAPTION_LINE_H + 2.0 * space::M;
        let card = container(column![header, rows, note].spacing(space::S)).width(Length::Fixed(size::PERMS_W)).height(Length::Fixed(h)).padding(space::M).style(|_| card_style());
        Some(self.popover(anchor, self.appear(card.into()), size::PERMS_W, h, Message::PartySync(Msg::ClosePerms)))
    }

    /// How tall the party block of the queue widget is (the list below starts after it).
    pub(super) fn party_queue_h(&self) -> f32 {
        if self.queue_history {
            return 0.0;
        }
        if self.party_dj() {
            let found = self.party_search_results().len();
            let open = self.party_engine.suggestions.open.len();
            let shown = if self.party_engine.all_suggestions { open } else { open.min(size::PARTY_SUGGEST_SHOWN) };
            return size::FIELD_H + space::S + found as f32 * size::QUEUE_ROW_H + if open > 0 { size::OPTIONS_HEADER_H + shown as f32 * size::QUEUE_ROW_H + if open > shown { size::OPTIONS_HEADER_H } else { 0.0 } } else { 0.0 } + space::S;
        }
        match self.party_level() {
            None => 0.0,
            Some(ps::Level::Nothing) => 2.0 * size::CAPTION_LINE_H + 2.0 * space::S,
            Some(_) => {
                let mine = self.my_suggestions().len();
                if mine == 0 { 0.0 } else { size::OPTIONS_HEADER_H + mine as f32 * size::QUEUE_ROW_H + space::S }
            }
        }
    }

    fn party_search_results(&self) -> Vec<Song> {
        let q = self.party_engine.search.trim();
        if q.is_empty() {
            return Vec::new();
        }
        self.library.as_ref().map(|l| l.search(q, 3).songs).unwrap_or_default()
    }

    /// One row of the party block: the cover, the title, a second line, and its buttons.
    pub(super) fn party_row<'a>(&'a self, cover: Option<String>, title: &str, second: String, buttons: Vec<Element<'a, Message>>, width: f32) -> Element<'a, Message> {
        let words_w = (width - space::L - space::M - size::QUEUE_COVER - space::S - buttons.len() as f32 * (size::TARGET + space::XS)).max(0.0);
        let shown = fit(title, words_w, ty::BODY);
        let second_shown = fit(&second, words_w, ty::CAPTION);
        let mut actions = row![].spacing(space::XS);
        for b in buttons {
            actions = actions.push(b);
        }
        container(
            row![
                self.art(cover.as_deref(), size::QUEUE_COVER),
                column![
                    cut_tip(title, &shown, text(shown.clone()).size(ty::BODY).wrapping(iced::widget::text::Wrapping::None)),
                    cut_tip(&second, &second_shown, text(second_shown.clone()).size(ty::CAPTION).color(pal().text_secondary).wrapping(iced::widget::text::Wrapping::None)),
                ]
                .width(Length::Fill),
                actions,
            ]
            .spacing(space::S)
            .align_y(Alignment::Center),
        )
        .height(Length::Fixed(size::QUEUE_ROW_H))
        .padding(queue_row_padding())
        .align_y(Alignment::Center)
        .into()
    }

    pub(super) fn party_section_head<'a>(&'a self, words: String, action: Option<Element<'a, Message>>) -> Element<'a, Message> {
        let mut r = row![label(&words), Space::new().width(Length::Fill)].align_y(Alignment::Center);
        if let Some(a) = action {
            r = r.push(a);
        }
        container(r).height(Length::Fixed(size::OPTIONS_HEADER_H)).padding(queue_row_padding()).align_y(Alignment::Center).into()
    }

    /// The party block between the queue's header and its list: the DJ's search and the suggestions, or a listener's own.
    pub(super) fn party_queue_block(&self) -> Option<Element<'_, Message>> {
        let h = self.party_queue_h();
        if h <= 0.0 {
            return None;
        }
        let width = self.queue_inner().map_or(size::QUEUE_W, |r| r.width);
        let mut col = column![].spacing(0.0);
        if self.party_dj() {
            let field = search_field(i18n::tr("Add from your library"), &self.party_engine.search, self.accent, |t| Message::PartySync(Msg::Search(t))).width(Length::Fill);
            col = col.push(container(field).padding(Padding { bottom: space::S, ..queue_row_padding() }));
            for s in self.party_search_results() {
                let add = self.item_action(ph::QUEUE, false, i18n::tr("Add to the queue"), Some(Message::PartySync(Msg::SearchAdd(Box::new(s.clone())))));
                col = col.push(self.party_row(s.cover_art.clone(), &s.title, s.artist.clone().unwrap_or_default(), vec![add], width));
            }
            let open = &self.party_engine.suggestions.open;
            if !open.is_empty() {
                let clear: Element<'_, Message> = quiet_button(i18n::tr("CLEAR"), self.accent).on_press(Message::PartySync(Msg::Clear)).into();
                col = col.push(self.party_section_head(i18n::trf("Suggested · {}", &[open.len().to_string()]), Some(clear)));
                let shown = if self.party_engine.all_suggestions { open.len() } else { size::PARTY_SUGGEST_SHOWN };
                for s in open.iter().take(shown) {
                    let by = match s.by.len() {
                        1 => s.by[0].clone(),
                        2 => i18n::trf("{} and 1 other", &[s.by[0].clone()]),
                        n => i18n::trf("{} and {} others", &[s.by[0].clone(), (n - 1).to_string()]),
                    };
                    let id = s.song.id.clone();
                    let cover = self.library.as_ref().and_then(|l| l.song(&id)).and_then(|x| x.cover_art.clone());
                    let buttons = vec![
                        self.item_action(ph::ARROW_ELBOW_DOWN_RIGHT, false, i18n::tr("Play next"), Some(Message::PartySync(Msg::Accept(id.clone(), true)))),
                        self.item_action(ph::QUEUE, false, i18n::tr("Add to the end of the queue"), Some(Message::PartySync(Msg::Accept(id.clone(), false)))),
                        self.item_action(ph::X, false, i18n::tr("Turn it down"), Some(Message::PartySync(Msg::Reject(id)))),
                    ];
                    col = col.push(self.party_row(cover, &s.song.title, by, buttons, width));
                }
                if open.len() > size::PARTY_SUGGEST_SHOWN {
                    // SHOW ALL lists every one here (the queue's own list moves down); SHOW LESS goes back.
                    let words = if self.party_engine.all_suggestions { i18n::tr("SHOW LESS").to_string() } else { i18n::trf("SHOW ALL ({})", &[open.len().to_string()]) };
                    col = col.push(container(quiet_button(words, self.accent).on_press(Message::PartySync(Msg::ShowAllSuggestions))).height(Length::Fixed(size::OPTIONS_HEADER_H)).padding(queue_row_padding()).align_y(Alignment::Center));
                }
            }
        } else if self.party_level() == Some(ps::Level::Nothing) {
            col = col.push(container(text(i18n::tr("The DJ isn't taking songs from the party now.")).size(ty::CAPTION).color(pal().text_secondary).wrapping(iced::widget::text::Wrapping::Word)).padding(Padding { top: space::S, bottom: space::S, ..queue_row_padding() }));
        } else {
            let mine = self.my_suggestions();
            col = col.push(self.party_section_head(i18n::trf("Your suggestions · {} of {}", &[mine.len().to_string(), ps::SUGGEST_MAX.to_string()]), None));
            for s in mine {
                let id = s.song.id.clone();
                let cover = self.library.as_ref().and_then(|l| l.song(&id)).and_then(|x| x.cover_art.clone());
                let back = self.item_action(ph::X, false, i18n::tr("Take it back"), Some(Message::PartySync(Msg::Withdraw(id))));
                col = col.push(self.party_row(cover, &s.song.title, i18n::tr("Waiting for the DJ").to_string(), vec![back], width));
            }
        }
        Some(container(col).width(Length::Fill).height(Length::Fixed(h)).clip(true).into())
    }
}

/// A whisper a party's app sends its DJ to add a song or take a suggestion back: handled, not shown to the user.
pub(super) fn is_party_note(m: &vizamba_core::activity::ChatMessage) -> bool {
    m.song_id.as_deref().is_some_and(|id| id.starts_with(ADD_PREFIX) || id.starts_with(DROP_PREFIX))
}

impl App {
    /// After the DJ lowered someone: their suggestions that are no longer allowed leave the list.
    fn prune_suggestions(&mut self) {
        let perms = self.party_engine.permissions.clone();
        for s in &mut self.party_engine.suggestions.open {
            s.by.retain(|b| perms.of(b) >= ps::Level::Suggest);
        }
        self.party_engine.suggestions.open.retain(|s| !s.by.is_empty());
    }

    /// A listener hears what the DJ did with their suggestions, and when the DJ changed what they may do.
    pub(super) fn party_listener_news(&mut self) {
        let Some(state) = self.party_engine.follower.current().cloned() else { return };
        let me = self.party_me();
        let dj = state.dj.clone();
        let mine: Vec<String> = state.suggestions.iter().filter(|s| s.by.contains(&me)).map(|s| s.song.id.clone()).collect();
        let gone: Vec<String> = self.party_engine.last_mine.iter().filter(|id| !mine.contains(id)).cloned().collect();
        for id in gone {
            if let Some(a) = state.answers.iter().rev().find(|a| a.song.id == id && a.by.contains(&me)) {
                self.notify_auto(if a.taken { i18n::trf("{} added “{}” to the queue.", &[dj.clone(), a.song.title.clone()]) } else { i18n::trf("{} turned down “{}”.", &[dj.clone(), a.song.title.clone()]) });
            }
        }
        self.party_engine.last_mine = mine;
        let level = state.permissions.of(&me);
        if self.party_engine.last_level.is_some_and(|l| l != level) {
            self.notify_auto(match level {
                ps::Level::Nothing => i18n::trf("{} isn't taking songs from you now.", &[dj]),
                ps::Level::Suggest => i18n::trf("{} lets you suggest songs now.", &[dj]),
                ps::Level::Add => i18n::trf("{} lets you add songs to the queue now.", &[dj]),
            });
        }
        self.party_engine.last_level = Some(level);
    }
}

#[cfg(test)]
mod tab_tests {
    use super::*;

    #[test]
    fn a_listener_who_joined_with_nothing_has_nothing_to_get_back() {
        use vizamba_storage::model::{QueueEntry, QueueSnapshot};
        let queue = |path: &str| QueueSnapshot { entries: vec![QueueEntry { id: 1, path: path.to_string(), meta: None }], ..Default::default() };
        let mut engine = PartyEngine::default();
        engine.keep_own(QueueSnapshot::default());
        // The DJ's first song is in the player by now; what is written to disk meanwhile is still the empty queue.
        engine.keep_own(queue("dj"));
        engine.forget_party();
        assert_eq!(engine.saved_queue.as_deref(), Some(&QueueSnapshot::default()));
        assert_eq!(engine.take_own(), None);
        // With a queue of their own, that one is kept and no later one replaces it.
        engine.keep_own(queue("own"));
        engine.keep_own(queue("dj"));
        engine.became_dj();
        assert_eq!(engine.take_own(), Some(queue("own")));
        // Someone who joined with nothing and became the DJ gets back what they played as DJ, should they hand on.
        engine.keep_own(QueueSnapshot::default());
        engine.became_dj();
        engine.keep_own(queue("as dj"));
        assert_eq!(engine.take_own(), Some(queue("as dj")));
    }

    #[test]
    fn a_new_dj_counts_from_the_service_clock() {
        let mut clock = ps::Clock::default();
        assert_eq!(service_now_ms(&clock, 5_000), None);
        // The service says 1 000 000 at this app's steady time 4 000, whatever the computer's clock shows.
        clock.add(Sample { sent: 3_990, service: 1_000_000, received: 4_010 });
        assert_eq!(service_now_ms(&clock, 5_000), Some(1_001_000));
    }
}
