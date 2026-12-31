use super::*;

/// A small deterministic random source, so every run is the same.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn upto(&mut self, n: i64) -> i64 {
        if n <= 0 { 0 } else { (self.next() % n as u64) as i64 }
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }
}

#[derive(Clone, Copy)]
struct Net {
    delay: i64,
    jitter: i64,
    loss: u64,
}

impl Net {
    const GOOD: Net = Net { delay: 30, jitter: 20, loss: 0 };
}

fn song(id: &str) -> PartySong {
    PartySong { id: id.into(), title: format!("Song {id}"), artist: "Band".into(), album: "Album".into(), duration_ms: 240_000 }
}

/// A pretend player: loading takes `load_ms`, a song can be sought once `seekable_after_ms` of loading has passed, a seek
/// holds the position still for `seek_cost_ms`.
#[derive(Clone, Default)]
struct Player {
    song: Option<String>,
    pos: f64,
    playing: bool,
    loading: Option<(PartySong, u64, bool, i64)>, // song, start, play, ready at
    loaded_at: i64,
    stall_until: i64,
    next: Option<PartySong>,
    load_ms: i64,
    seekable_after_ms: i64,
    seek_cost_ms: i64,
    loads: u32,
    /// Songs that actually started playing (a load replaced while in progress never starts).
    started: u32,
    seeks: u32,
    /// Times (true) at which the sound stopped for a moment while it should have played.
    gaps: u32,
}

impl Player {
    fn report(&self, now: i64) -> Report {
        // An ended song with nothing after it is reported as no song (the apps do the same), so it is loaded again.
        let ended = !self.playing && self.song.is_some() && self.pos >= 240_000.0 - 1.0;
        Report { song: if ended { None } else { self.song.clone() }, position_ms: self.pos as i64, playing: self.playing, can_seek: now - self.loaded_at >= self.seekable_after_ms }
    }
    fn act(&mut self, now: i64, a: Action) {
        match a {
            Action::Load { song, start_ms, play } => {
                self.loads += 1;
                self.loading = Some((song, start_ms, play, now + self.load_ms));
            }
            Action::Seek(ms) => {
                self.seeks += 1;
                self.pos = ms as f64;
                self.stall_until = now + self.seek_cost_ms;
                if self.playing {
                    self.gaps += 1;
                }
            }
            Action::Play => self.playing = true,
            Action::Pause => self.playing = false,
            Action::Next(n) => self.next = n,
        }
    }
    fn tick(&mut self, now: i64, dt: i64) {
        if let Some((s, start, play, at)) = self.loading.clone() {
            if now >= at {
                self.song = Some(s.id.clone());
                self.pos = start as f64;
                self.playing = play;
                self.loading = None;
                self.loaded_at = now;
                self.started += 1;
            }
        }
        if self.playing && self.song.is_some() && now >= self.stall_until {
            self.pos += dt as f64;
            // The end of a song: the next one follows on gaplessly when it was loaded ahead.
            if self.pos >= 240_000.0 {
                match self.next.take() {
                    Some(n) => {
                        self.song = Some(n.id);
                        self.pos -= 240_000.0;
                        self.loaded_at = now - self.seekable_after_ms;
                    }
                    None => {
                        self.playing = false;
                        self.pos = 240_000.0;
                    }
                }
            }
        }
    }
}

/// A message on its way: arrives at `at` (true time).
struct Flight<T> {
    at: i64,
    to: usize,
    what: T,
}

struct Member {
    skew: i64,
    clock: Clock,
    follower: Follower,
    writer: Writer,
    player: Player,
    net: Net,
    /// Cut off from the service between these true times.
    offline: Option<(i64, i64)>,
    /// When the next clock measurement is due (true time).
    clock_due: i64,
}

impl Member {
    fn local(&self, t: i64) -> i64 {
        t + self.skew
    }
    fn service_now(&self, t: i64) -> i64 {
        self.clock.service(self.local(t))
    }
    fn reachable(&self, t: i64) -> bool {
        self.offline.is_none_or(|(a, b)| t < a || t >= b)
    }
}

/// The party: member 0 is the first DJ. The service's clock is true time.
struct Sim {
    t: i64,
    rng: Rng,
    members: Vec<Member>,
    dj: usize,
    state: SyncState,
    to_service: Vec<Flight<SyncState>>,
    to_member: Vec<Flight<SyncState>>,
    /// Offsets (member − DJ, ms) with the moment they were read: (true time, member, offset).
    offsets: Vec<(i64, usize, i64)>,
}

impl Sim {
    fn new(n: usize, net: Net, skews: &[i64]) -> Sim {
        let members = (0..n)
            .map(|i| Member {
                skew: skews.get(i).copied().unwrap_or(0),
                clock: Clock::default(),
                follower: Follower::default(),
                writer: Writer::default(),
                player: Player { load_ms: 400, seekable_after_ms: 0, seek_cost_ms: 60, ..Default::default() },
                net,
                offline: None,
                clock_due: 0,
            })
            .collect();
        Sim { t: 1_000_000, rng: Rng(7), members, dj: 0, state: SyncState::default(), to_service: Vec::new(), to_member: Vec::new(), offsets: Vec::new() }
    }

    fn trip(&mut self, net: Net) -> i64 {
        net.delay + self.rng.upto(net.jitter)
    }

    fn name(i: usize) -> String {
        format!("m{i}")
    }

    /// The DJ's own player does something by hand.
    fn dj_do(&mut self, a: Action) {
        let t = self.t;
        let dj = self.dj;
        // The DJ's player acts at once (no loading wait for the DJ's own song in these tests).
        match a {
            Action::Load { song, start_ms, play } => {
                let p = &mut self.members[dj].player;
                p.song = Some(song.id);
                p.pos = start_ms as f64;
                p.playing = play;
                p.loaded_at = t;
            }
            other => self.members[dj].player.act(t, other),
        }
    }

    fn hand_over(&mut self, to: usize) {
        self.dj = to;
        let s = self.state.clone();
        let now = self.members[to].service_now(self.t);
        self.members[to].writer.adopt(&s, now);
    }

    fn run(&mut self, ms: i64) {
        let end = self.t + ms;
        let dt = 50;
        while self.t < end {
            self.t += dt;
            let t = self.t;
            // Clocks: five quick measurements at the start, then one every 30 s.
            for i in 0..self.members.len() {
                if t >= self.members[i].clock_due && self.members[i].reachable(t) {
                    let net = self.members[i].net;
                    for _ in 0..if self.members[i].clock.known() { 3 } else { 8 } {
                        let (up, down) = (self.trip(net), self.trip(net));
                        let m = &mut self.members[i];
                        let sent = m.local(t);
                        m.clock.add(Sample { sent, service: t + up, received: sent + up + down });
                    }
                    self.members[i].clock_due = t + 30_000;
                }
            }
            // The DJ writes.
            let dj = self.dj;
            let report = {
                let p = &self.members[dj].player;
                DjReport { song: p.song.as_ref().map(|id| song(id)), position_ms: p.pos as i64, playing: p.playing, next: p.next.iter().cloned().collect(), repeat: 0, shuffle: false, ..Default::default() }
            };
            let now = self.members[dj].service_now(t);
            if let Some(s) = self.members[dj].writer.step(&Self::name(dj), now, &report) {
                if self.members[dj].reachable(t) && !self.rng.chance(self.members[dj].net.loss) {
                    let at = t + self.trip(self.members[dj].net);
                    self.to_service.push(Flight { at, to: 0, what: s });
                }
            }
            // The service takes what arrived and hands it on (a live channel: one message per change, possibly lost,
            // then sent again with the next change).
            let (arrived, later): (Vec<_>, Vec<_>) = self.to_service.drain(..).partition(|f| f.at <= t);
            self.to_service = later;
            for f in arrived {
                if f.what.dj != Self::name(self.dj) {
                    continue; // only the DJ may write
                }
                self.state = SyncState { revision: self.state.revision + 1, ..f.what };
                for i in 0..self.members.len() {
                    if i != self.dj && self.members[i].reachable(t) && !self.rng.chance(self.members[i].net.loss) {
                        let at = t + self.trip(self.members[i].net);
                        self.to_member.push(Flight { at, to: i, what: self.state.clone() });
                    }
                }
            }
            // Coming back online: the newest state is read at once.
            for i in 0..self.members.len() {
                if let Some((_, b)) = self.members[i].offline {
                    if t >= b && t - dt < b {
                        let at = t + self.trip(self.members[i].net);
                        self.to_member.push(Flight { at, to: i, what: self.state.clone() });
                    }
                }
            }
            let (arrived, later): (Vec<_>, Vec<_>) = self.to_member.drain(..).partition(|f| f.at <= t);
            self.to_member = later;
            for f in arrived {
                if self.members[f.to].reachable(t) {
                    self.members[f.to].follower.state(f.what);
                }
            }
            // Members follow.
            for i in 0..self.members.len() {
                if i == self.dj {
                    self.members[i].follower = Follower::default();
                    continue;
                }
                let now = self.members[i].service_now(t);
                let r = self.members[i].player.report(t);
                let actions = self.members[i].follower.step(now, &r);
                for a in actions {
                    self.members[i].player.act(t, a);
                }
            }
            for i in 0..self.members.len() {
                self.members[i].player.tick(t, dt);
            }
            // Measured: what each member plays against the DJ, on the same song while both play.
            let d = &self.members[self.dj].player;
            for i in 0..self.members.len() {
                let p = &self.members[i].player;
                if i != self.dj && p.playing && d.playing && p.song.is_some() && p.song == d.song && t >= p.stall_until {
                    self.offsets.push((t, i, (p.pos - d.pos) as i64));
                }
            }
        }
    }

    /// The share (0..=1) of readings since `from` whose difference is under `ms`.
    fn within(&self, from: i64, ms: i64) -> f64 {
        let all: Vec<_> = self.offsets.iter().filter(|(t, ..)| *t >= from).collect();
        if all.is_empty() {
            return 0.0;
        }
        all.iter().filter(|(_, _, o)| o.abs() < ms).count() as f64 / all.len() as f64
    }

    fn worst(&self, from: i64) -> i64 {
        self.offsets.iter().filter(|(t, ..)| *t >= from).map(|(_, _, o)| o.abs()).max().unwrap_or(0)
    }

    fn on(&self, i: usize) -> Option<String> {
        self.members[i].player.song.clone()
    }
}

fn start_party(sim: &mut Sim) {
    sim.dj_do(Action::Load { song: song("a"), start_ms: 30_000, play: true });
    sim.run(6_000);
}

#[test]
fn listeners_follow_a_new_song_by_themselves() {
    let mut sim = Sim::new(3, Net::GOOD, &[0, 2_000, -3_000]);
    start_party(&mut sim);
    assert_eq!(sim.on(1).as_deref(), Some("a"));
    sim.dj_do(Action::Load { song: song("b"), start_ms: 0, play: true });
    let changed = sim.t;
    sim.run(1_500);
    assert_eq!((sim.on(1).as_deref(), sim.on(2).as_deref()), (Some("b"), Some("b")), "no Previous needed");
    sim.run(20_000);
    let share = sim.within(changed + 5_000, DEAD_ZONE_MS);
    eprintln!("new song: {:.1}% within {DEAD_ZONE_MS} ms from 5 s after the change, worst {} ms", share * 100.0, sim.worst(changed + 5_000));
    assert!(share >= 0.95, "{share}");
    // Each member loaded the new song once and corrected the load time with at most one seek.
    for (i, member) in sim.members.iter().enumerate().take(3).skip(1) {
        assert_eq!(member.player.loads, 2, "member {i}");
        assert!(member.player.seeks <= 2, "member {i}: {}", member.player.seeks);
    }
}

#[test]
fn a_song_that_follows_on_by_itself_is_in_step_from_its_start() {
    let mut sim = Sim::new(2, Net::GOOD, &[0, 1_500]);
    sim.dj_do(Action::Load { song: song("a"), start_ms: 225_000, play: true });
    sim.dj_do(Action::Next(Some(song("b"))));
    sim.run(10_000);
    let seeks = sim.members[1].player.seeks;
    sim.run(10_000); // "a" ends at 240 s: both go on to "b" by themselves
    assert_eq!(sim.on(0).as_deref(), Some("b"));
    assert_eq!(sim.on(1).as_deref(), Some("b"));
    assert_eq!(sim.members[1].player.loads, 1, "the next song was loaded ahead, not asked for");
    assert_eq!(sim.members[1].player.seeks, seeks, "nothing to correct at the start of the song");
    eprintln!("follow-on: worst {} ms over the change", sim.worst(sim.t - 10_000));
    assert!(sim.worst(sim.t - 10_000) < 150);
}

#[test]
fn pause_resume_and_seek_are_followed() {
    let mut sim = Sim::new(2, Net::GOOD, &[0, -800]);
    start_party(&mut sim);
    sim.dj_do(Action::Pause);
    sim.run(700);
    assert!(!sim.members[1].player.playing, "paused within 700 ms");
    sim.run(3_000);
    sim.dj_do(Action::Play);
    sim.run(700);
    assert!(sim.members[1].player.playing, "playing again within 700 ms");
    sim.run(6_000);
    sim.dj_do(Action::Seek(120_000));
    let at = sim.t;
    sim.run(6_000);
    let diff = (sim.members[1].player.pos - sim.members[0].player.pos).abs();
    assert!(diff < 150.0, "after the DJ's seek: {diff} ms");
    eprintln!("seek: worst {} ms from 3 s after", sim.worst(at + 3_000));
}

#[test]
fn joining_mid_song_lands_in_step() {
    let mut sim = Sim::new(2, Net::GOOD, &[0, 4_000]);
    sim.members[1].offline = Some((0, 1_020_000));
    sim.dj_do(Action::Load { song: song("a"), start_ms: 90_000, play: true });
    sim.run(30_000); // member 1 joins at 1 020 000
    assert_eq!(sim.on(1).as_deref(), Some("a"));
    let share = sim.within(sim.t - 20_000, DEAD_ZONE_MS);
    eprintln!("join: {:.1}% within {DEAD_ZONE_MS} ms, seeks {}", share * 100.0, sim.members[1].player.seeks);
    assert!(share >= 0.95);
    assert!(sim.members[1].player.seeks <= 1);
}

#[test]
fn a_new_dj_takes_over_with_no_gap() {
    let mut sim = Sim::new(3, Net::GOOD, &[0, 700, -1_200]);
    start_party(&mut sim);
    sim.run(15_000);
    let before: Vec<(u32, u32, u32)> = sim.members.iter().map(|m| (m.player.loads, m.player.seeks, m.player.gaps)).collect();
    sim.hand_over(1);
    sim.run(20_000);
    let after: Vec<(u32, u32, u32)> = sim.members.iter().map(|m| (m.player.loads, m.player.seeks, m.player.gaps)).collect();
    assert_eq!(before, after, "nobody's player was told to do anything");
    assert!(sim.within(sim.t - 15_000, DEAD_ZONE_MS) >= 0.95);
}

#[test]
fn fast_skipping_ends_on_the_last_song_without_queued_restarts() {
    let mut sim = Sim::new(2, Net { delay: 80, jitter: 60, loss: 0 }, &[0, 300]);
    sim.members[1].player.load_ms = 1_500;
    start_party(&mut sim);
    let started = sim.members[1].player.started;
    for s in ["b", "c", "d", "e", "f"] {
        sim.dj_do(Action::Load { song: song(s), start_ms: 0, play: true });
        sim.run(400);
    }
    sim.run(8_000);
    assert_eq!(sim.on(1).as_deref(), Some("f"));
    let extra = sim.members[1].player.started - started;
    eprintln!("fast skips: {extra} songs started for 5 skips in 2 s");
    assert!(extra <= 2, "a newer song replaces the one loading: {extra}");
    assert!(sim.within(sim.t - 3_000, DEAD_ZONE_MS) >= 0.95);
}

#[test]
fn a_listener_that_was_cut_off_catches_up_by_itself() {
    let mut sim = Sim::new(2, Net::GOOD, &[0, 0]);
    start_party(&mut sim);
    let back = sim.t + 20_000;
    sim.members[1].offline = Some((sim.t, back));
    sim.run(5_000);
    sim.dj_do(Action::Load { song: song("b"), start_ms: 0, play: true }); // missed while cut off
    sim.run(15_000);
    assert_eq!(sim.on(1).as_deref(), Some("a"), "still playing the last state while cut off");
    sim.run(2_000);
    assert_eq!(sim.on(1).as_deref(), Some("b"), "back in step without pressing anything");
    sim.run(6_000);
    assert!(sim.within(back + 4_000, DEAD_ZONE_MS) >= 0.95);
}

#[test]
fn bad_networks_and_far_off_clocks_still_hold_the_targets() {
    let mut sim = Sim::new(5, Net { delay: 120, jitter: 150, loss: 10 }, &[3_000, 5_000, -5_000, 37, 2_500]);
    for m in sim.members.iter_mut().skip(1) {
        m.player.load_ms = 900;
        m.player.seekable_after_ms = 3_000; // a song still arriving can not be sought at once
    }
    start_party(&mut sim);
    sim.dj_do(Action::Load { song: song("b"), start_ms: 0, play: true });
    let changed = sim.t;
    sim.run(60_000);
    let p95 = sim.within(changed + 10_000, 100);
    let p99 = sim.within(changed + 10_000, 250);
    eprintln!("bad network: {:.1}% within 100 ms, {:.1}% within 250 ms, worst {} ms", p95 * 100.0, p99 * 100.0, sim.worst(changed + 10_000));
    assert!(p95 >= 0.95 && p99 >= 0.99);
    for (i, member) in sim.members.iter().enumerate().take(5).skip(1) {
        assert!(member.player.seeks <= 3, "member {i} sought {} times", member.player.seeks);
    }
}

#[test]
fn a_song_missing_from_the_library_comes_with_what_is_needed_to_play_and_show_it() {
    let mut f = Follower::default();
    f.state(SyncState { revision: 1, dj: "dj".into(), now: Some(Anchor { song: song("x"), playing: true, position_ms: 5_000, at_ms: 0 }), ..Default::default() });
    let acts = f.step(1_000, &Report::default());
    assert!(acts.iter().any(|a| matches!(a, Action::Load { song, start_ms: 6_000, play: true } if song.title == "Song x" && song.duration_ms > 0)));
}

#[test]
fn late_and_reordered_states_are_ignored() {
    let mut f = Follower::default();
    let s = |rev, id: &str| SyncState { revision: rev, dj: "dj".into(), now: Some(Anchor { song: song(id), playing: true, position_ms: 0, at_ms: 0 }), ..Default::default() };
    assert!(f.state(s(5, "new")));
    assert!(!f.state(s(4, "old")), "an older revision that arrives late changes nothing");
    assert_eq!(f.current().unwrap().now.as_ref().unwrap().song.id, "new");
}

#[test]
fn a_listener_may_pause_here_and_play_rejoins() {
    let mut sim = Sim::new(2, Net::GOOD, &[0, 0]);
    start_party(&mut sim);
    let now = sim.members[1].service_now(sim.t);
    sim.members[1].follower.pause_here(true, now);
    sim.run(3_000);
    assert!(!sim.members[1].player.playing);
    assert!(sim.members[0].player.playing, "the others go on");
    let now = sim.members[1].service_now(sim.t);
    sim.members[1].follower.pause_here(false, now);
    sim.run(5_000);
    assert!(sim.members[1].player.playing);
    assert!(sim.within(sim.t - 2_000, DEAD_ZONE_MS) >= 0.95, "rejoined where the DJ is");
}

#[test]
fn the_clock_takes_the_answer_with_the_shortest_trip() {
    let mut c = Clock::default();
    c.add(Sample { sent: 0, service: 10_400, received: 800 }); // slow: offset 10 000 ± 400
    c.add(Sample { sent: 1_000, service: 12_020, received: 1_040 }); // fast: offset 11 000 ± 20
    c.add(Sample { sent: 2_000, service: 12_900, received: 2_600 });
    assert!((c.service(5_000) - 16_000).abs() <= 300, "{}", c.service(5_000));
    assert_eq!(c.best_trip(), Some(40));
}

#[test]
fn a_players_start_up_delay_is_learned_so_later_songs_start_in_step() {
    // Measured on a real run: songs started about 125 ms late, just inside the dead zone, and stayed there.
    let mut sim = Sim::new(2, Net::GOOD, &[0, 0]);
    sim.members[1].player.load_ms = 125;
    start_party(&mut sim);
    let mut last_seeks = sim.members[1].player.seeks;
    for (n, s) in ["b", "c", "d", "e"].into_iter().enumerate() {
        sim.dj_do(Action::Load { song: song(s), start_ms: 0, play: true });
        let at = sim.t;
        sim.run(4_000);
        let worst = sim.worst(at + 1_000);
        eprintln!("start-up delay: song {s}: worst {worst} ms, seeks {}", sim.members[1].player.seeks - last_seeks);
        if n >= 2 {
            assert!(worst < 100, "song {s}: {worst} ms");
            assert_eq!(sim.members[1].player.seeks, last_seeks, "song {s} needed no seek");
        }
        last_seeks = sim.members[1].player.seeks;
    }
}

#[test]
fn a_member_that_goes_on_to_the_next_song_first_is_not_sent_back() {
    // The DJ's new anchor reaches this member 300 ms after both players went on to the next song by themselves.
    let mut sim = Sim::new(2, Net { delay: 300, jitter: 20, loss: 0 }, &[0, 0]);
    sim.dj_do(Action::Load { song: song("a"), start_ms: 225_000, play: true });
    sim.dj_do(Action::Next(Some(song("b"))));
    sim.run(10_000);
    let loads = sim.members[1].player.loads;
    sim.run(10_000);
    assert_eq!(sim.on(1).as_deref(), Some("b"));
    assert_eq!(sim.members[1].player.loads, loads, "it was not sent back to the old song");
    assert!(sim.worst(sim.t - 8_000) < 150, "{}", sim.worst(sim.t - 8_000));
}

#[test]
fn a_member_whose_song_ended_starts_it_again_when_the_dj_does() {
    // Repeat One at the DJ: the song ends, then the DJ starts it again from 0.
    let mut sim = Sim::new(2, Net::GOOD, &[0, 0]);
    sim.dj_do(Action::Load { song: song("a"), start_ms: 230_000, play: true });
    sim.run(12_000);
    assert!(!sim.members[1].player.playing, "both ended");
    sim.dj_do(Action::Load { song: song("a"), start_ms: 0, play: true });
    sim.run(5_000);
    assert!(sim.members[1].player.playing, "the member plays the song again");
    assert!(sim.within(sim.t - 2_000, DEAD_ZONE_MS) >= 0.95);
}

#[test]
fn suggestions_merge_by_song_and_each_person_has_at_most_three_open() {
    let mut s = Suggestions::default();
    assert!(s.add("bob", song("a")));
    assert!(s.add("cara", song("a")), "the same song from someone else joins the entry");
    assert!(!s.add("bob", song("a")), "not twice from one person");
    assert_eq!(s.open.len(), 1);
    assert_eq!(s.open[0].by, vec!["bob", "cara"]);
    assert!(s.add("bob", song("b")) && s.add("bob", song("c")));
    assert!(!s.add("bob", song("d")), "a fourth open one is turned away");
    assert_eq!(s.of("bob"), 3);
    assert_eq!(s.take("b").map(|x| x.by), Some(vec!["bob".to_string()]));
    assert!(s.add("bob", song("d")), "room again once the DJ took one");
    s.withdraw("cara", None);
    assert_eq!(s.open[0].by, vec!["bob"]);
    s.withdraw("bob", Some("a"));
    assert!(s.open.iter().all(|x| x.song.id != "a"));
}

#[test]
fn permissions_default_to_suggest_and_a_person_may_have_their_own() {
    let mut p = Permissions::default();
    assert_eq!(p.of("anyone"), Level::Suggest);
    p.people.insert("bob".into(), Level::Add);
    p.everyone = Level::Nothing;
    assert_eq!((p.of("bob"), p.of("cara")), (Level::Add, Level::Nothing));
    // An older DJ's state without the field reads as the default.
    let s: SyncState = serde_json::from_str(r#"{"revision":1}"#).unwrap();
    assert_eq!(s.permissions, Permissions::default());
}

#[test]
fn answers_are_kept_and_a_new_dj_carries_on_with_the_open_suggestions() {
    let mut s = Suggestions::default();
    s.add("bob", song("a"));
    s.add("cara", song("b"));
    assert!(s.answer("a", true).is_some());
    assert_eq!(s.answers.last().map(|a| (a.song.id.as_str(), a.taken)), Some(("a", true)));
    let state = SyncState { suggestions: s.open.clone(), answers: s.answers.clone(), ..Default::default() };
    let mut next = Suggestions::default();
    next.adopt(&state);
    assert_eq!(next.open.len(), 1, "the new DJ sees what is still open");
    assert_eq!(next.answers.len(), 1);
    for i in 0..20 {
        next.add("dan", song(&format!("x{i}")));
        next.answer(&format!("x{i}"), false);
    }
    assert_eq!(next.answers.len(), ANSWERS_KEPT);
}

#[test]
fn a_state_without_the_new_field_still_reads() {
    let s: SyncState = serde_json::from_str(r#"{"revision":1,"dj":"ann"}"#).unwrap();
    assert!(!s.dj_local);
    // A DJ playing a file of their own says so, plays nothing for the others, and says so no longer with a server song.
    let mut w = Writer::default();
    let own = DjReport { local: true, playing: true, ..Default::default() };
    let sent = w.step("ann", 1_000, &own).expect("the first state is written");
    assert!(sent.dj_local && sent.now.is_none());
    let next = DjReport { song: Some(song("s1")), playing: true, ..Default::default() };
    assert!(!w.step("ann", 1_100, &next).expect("a new song is written").dj_local);
    assert!(w.step("ann", 1_200, &own).expect("going to a local file is written at once").dj_local);
}

#[test]
fn a_new_dj_who_had_paused_here_does_not_pause_the_party() {
    let mut sim = Sim::new(3, Net::GOOD, &[0, 700, -1_200]);
    start_party(&mut sim);
    sim.run(15_000);
    sim.members[1].player.playing = false;
    sim.hand_over(1);
    sim.run(20_000);
    assert!(sim.members[0].player.playing && sim.members[2].player.playing, "a handover sends nothing to anyone's player");
    assert_eq!(sim.state.dj, Sim::name(1), "the state is theirs now");
    // Once they press play, the party is where they are.
    sim.members[1].player.playing = true;
    sim.run(5_000);
    assert_eq!(sim.on(0), sim.on(1));
}

#[test]
fn a_new_dj_still_paused_when_the_song_ends_is_followed_then() {
    let mut sim = Sim::new(3, Net::GOOD, &[0, 700, -1_200]);
    start_party(&mut sim);
    sim.run(15_000);
    sim.members[1].player.playing = false;
    sim.hand_over(1);
    sim.run(240_000);
    assert!(sim.state.now.as_ref().is_some_and(|a| !a.playing), "the state says what the DJ's player does");
}
