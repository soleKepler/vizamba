use serde::{Deserialize, Serialize};

/// The version of the party protocol this app speaks (sent with every party call).
pub const PROTOCOL: u32 = 2;

/// No correction this long after a song started, a seek or a resume (the first readings are unreliable).
pub const SETTLE_MS: i64 = 2_000;
/// Differences under this are left alone.
pub const DEAD_ZONE_MS: i64 = 150;
/// A difference under this is corrected only once it has held for `HOLD_MS`.
pub const LARGE_MS: i64 = 1_000;
pub const HOLD_MS: i64 = 5_000;
/// At most one seek in this long.
pub const SEEK_GAP_MS: i64 = 10_000;
/// A song asked for that has not started by then is asked for again.
pub const LOAD_RETRY_MS: i64 = 10_000;
/// A member whose player went on to the next song by itself waits this long for the DJ's new anchor before being put back.
pub const MOVED_ON_WAIT_MS: i64 = 3_000;
/// The DJ writes a fresh anchor at least this often, so a member can tell that the DJ is still there.
pub const DJ_BEAT_MS: i64 = 5_000;
/// The DJ's own position jumping by more than this against where it should be means the DJ sought.
pub const DJ_JUMP_MS: i64 = 500;
/// How many songs after the current one are shared, for loading ahead.
pub const NEXT_SHARED: usize = 10;

/// A song as the party knows it: enough to play it by its id and to show it without the library.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartySong {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub duration_ms: u64,
}

/// What the DJ plays: the song, playing or not, and where it is: `position_ms` at service time `at_ms`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Anchor {
    pub song: PartySong,
    pub playing: bool,
    pub position_ms: u64,
    pub at_ms: i64,
}

impl Anchor {
    /// Where the song is at service time `now`.
    pub fn position_at(&self, now: i64) -> i64 {
        let p = i64::try_from(self.position_ms).unwrap_or(i64::MAX).saturating_add(if self.playing { now.saturating_sub(self.at_ms).max(0) } else { 0 });
        if self.song.duration_ms > 0 { p.min(self.song.duration_ms as i64) } else { p }
    }
}

/// The party's state as the DJ writes it (the service numbers it with `revision`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncState {
    #[serde(default)]
    pub revision: u64,
    #[serde(default)]
    pub dj: String,
    #[serde(default)]
    pub now: Option<Anchor>,
    /// The DJ is playing a file only they have: there is no `now`, and the others wait.
    #[serde(default)]
    pub dj_local: bool,
    /// The next songs of the DJ's queue, in order.
    #[serde(default)]
    pub next: Vec<PartySong>,
    /// 0 off, 1 all, 2 one.
    #[serde(default)]
    pub repeat: u8,
    #[serde(default)]
    pub shuffle: bool,
    /// What the others may do (the DJ decides).
    #[serde(default)]
    pub permissions: Permissions,
    /// The open suggestions, merged by song, in the order they came.
    #[serde(default)]
    pub suggestions: Vec<Suggestion>,
    /// The DJ's last answers to suggestions (taken or turned down), so the people who made them hear of it.
    #[serde(default)]
    pub answers: Vec<Answer>,
}

/// What the DJ did with a suggestion.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    pub song: PartySong,
    pub by: Vec<String>,
    pub taken: bool,
}

/// How many answers the state keeps.
pub const ANSWERS_KEPT: usize = 10;

/// What a listener may do with the DJ's queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Nothing,
    Suggest,
    Add,
}

/// The DJ's choice for everyone, and the people who have their own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Permissions {
    pub everyone: Level,
    #[serde(default)]
    pub people: std::collections::BTreeMap<String, Level>,
}

impl Default for Permissions {
    fn default() -> Self {
        Permissions { everyone: Level::Suggest, people: Default::default() }
    }
}

impl Permissions {
    pub fn of(&self, user: &str) -> Level {
        self.people.get(user).copied().unwrap_or(self.everyone)
    }
}

/// A song suggested to the DJ, and by whom.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Suggestion {
    pub song: PartySong,
    pub by: Vec<String>,
}

/// At most this many open suggestions per person.
pub const SUGGEST_MAX: usize = 3;

/// The DJ's list of open suggestions: the same song from several people is one entry; a person's fourth open one is
/// turned away.
#[derive(Clone, Debug, Default)]
pub struct Suggestions {
    pub open: Vec<Suggestion>,
    /// The latest answers, newest last.
    pub answers: Vec<Answer>,
}

impl Suggestions {
    /// How many open suggestions `user` has.
    pub fn of(&self, user: &str) -> usize {
        self.open.iter().filter(|s| s.by.iter().any(|b| b == user)).count()
    }

    /// `from` suggests `song`. False when it is turned away (too many open, or already theirs).
    pub fn add(&mut self, from: &str, song: PartySong) -> bool {
        if let Some(s) = self.open.iter_mut().find(|s| s.song.id == song.id) {
            if s.by.iter().any(|b| b == from) {
                return false;
            }
            s.by.push(from.to_string());
            return true;
        }
        if self.of(from) >= SUGGEST_MAX {
            return false;
        }
        self.open.push(Suggestion { song, by: vec![from.to_string()] });
        true
    }

    /// The DJ took it (into the queue) or turned it down: it leaves the list.
    pub fn take(&mut self, song_id: &str) -> Option<Suggestion> {
        let at = self.open.iter().position(|s| s.song.id == song_id)?;
        Some(self.open.remove(at))
    }

    /// The DJ took it (`taken`) or turned it down: it leaves the list and the answer is kept for the people who made it.
    pub fn answer(&mut self, song_id: &str, taken: bool) -> Option<Suggestion> {
        let s = self.take(song_id)?;
        self.answers.push(Answer { song: s.song.clone(), by: s.by.clone(), taken });
        if self.answers.len() > ANSWERS_KEPT {
            self.answers.remove(0);
        }
        Some(s)
    }

    /// Carry on from the state a new DJ takes over (a handover or a takeover).
    pub fn adopt(&mut self, s: &SyncState) {
        self.open = s.suggestions.clone();
        self.answers = s.answers.clone();
    }

    /// The person took their suggestion back, or left the party.
    pub fn withdraw(&mut self, from: &str, song_id: Option<&str>) {
        for s in &mut self.open {
            if song_id.is_none_or(|id| s.song.id == id) {
                s.by.retain(|b| b != from);
            }
        }
        self.open.retain(|s| !s.by.is_empty());
    }
}

// ---------------------------------------------------------------- the clock

/// One measurement of the service's clock: asked at `sent` and answered at `received` (this app's monotonic clock, ms),
/// the service said `service`.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub sent: i64,
    pub service: i64,
    pub received: i64,
}

/// The offset from this app's monotonic clock to service time, measured the way NTP does: of the last few answers, the
/// one with the shortest round trip counts (its error is at most half that trip).
#[derive(Clone, Debug, Default)]
pub struct Clock {
    samples: Vec<(i64, i64)>, // (round trip, offset)
    offset: Option<i64>,
}

impl Clock {
    const KEEP: usize = 8;

    pub fn add(&mut self, s: Sample) {
        if s.received < s.sent {
            return;
        }
        let trip = s.received - s.sent;
        let offset = s.service.saturating_sub((s.sent + s.received) / 2);
        self.samples.push((trip, offset));
        if self.samples.len() > Self::KEEP {
            self.samples.remove(0);
        }
        let best = self.samples.iter().min_by_key(|(t, _)| *t).map(|(_, o)| *o).unwrap_or(offset);
        // Smoothed, so one lucky answer does not move everything at once; the first sets it.
        self.offset = Some(match self.offset {
            Some(old) if best.saturating_sub(old).saturating_abs() < 1_000 => old + (best - old) / 2,
            _ => best,
        });
    }

    pub fn known(&self) -> bool {
        self.offset.is_some()
    }

    /// Service time for this app's monotonic `local` time.
    pub fn service(&self, local: i64) -> i64 {
        local + self.offset.unwrap_or(0)
    }

    /// The shortest round trip measured (how far the offset can be off, twice over).
    pub fn best_trip(&self) -> Option<i64> {
        self.samples.iter().map(|(t, _)| *t).min()
    }
}

// ---------------------------------------------------------------- following

/// What this member's player is doing, read every tick.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// The song it is on (`None`: nothing loaded, or the song ended and nothing follows).
    pub song: Option<String>,
    pub position_ms: i64,
    pub playing: bool,
    /// The song can be entered part-way now (a song still arriving may not be).
    pub can_seek: bool,
}

/// What the player should do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Load this song and start it at `start_ms`, playing or paused. Replaces whatever the player had.
    Load { song: PartySong, start_ms: u64, play: bool },
    Seek(u64),
    Play,
    Pause,
    /// Load this song ahead, to follow on gaplessly (`None`: nothing follows).
    Next(Option<PartySong>),
}

/// One member following the DJ.
#[derive(Clone, Debug, Default)]
pub struct Follower {
    state: Option<SyncState>,
    /// The song asked for and when (service time), until the player is on it.
    asked: Option<(String, i64)>,
    settle_until: i64,
    last_seek: Option<i64>,
    /// Since when a medium difference has held.
    held_since: Option<i64>,
    next_sent: Option<Option<String>>,
    /// The member paused here on their own: nothing is done until they play again.
    pub paused_here: bool,
    /// The last difference measured (player minus DJ), for the debug log.
    pub last_offset: Option<i64>,
    /// How far this player's seeks land from where they were sent (learned), added to every seek.
    bias: i64,
    /// A seek was made: the first reading after it settles teaches `bias`.
    check_seek: bool,
    /// The asked-for song has just started: one correction at once, for the time loading took.
    started: bool,
    /// How long this player takes to start a song (learned from how late songs started), added to where it is asked to
    /// start, so a new song starts in step instead of a little behind.
    load_lag: i64,
    /// Since when the player has been on the DJ's next song, ahead of the DJ's state.
    moved_on: Option<i64>,
}

impl Follower {
    /// A newer state from the service. Older or repeated ones (late, reordered) are ignored. Returns whether it was taken.
    pub fn state(&mut self, s: SyncState) -> bool {
        if self.state.as_ref().is_some_and(|old| old.revision >= s.revision && old.dj == s.dj) {
            return false;
        }
        let song_changed = self.state.as_ref().and_then(|o| o.now.as_ref()).map(|a| &a.song.id) != s.now.as_ref().map(|a| &a.song.id);
        let resumed = s.now.as_ref().is_some_and(|a| a.playing) && !self.state.as_ref().and_then(|o| o.now.as_ref()).is_some_and(|a| a.playing);
        if song_changed || resumed {
            self.held_since = None;
        }
        // A new start of the DJ's (the same song again, a jump, play after a pause) makes a song asked for earlier due again.
        let restarted = match (self.state.as_ref().and_then(|o| o.now.as_ref()), s.now.as_ref()) {
            (Some(o), Some(n)) => o.song.id == n.song.id && (o.playing != n.playing || (o.position_at(n.at_ms) - n.position_ms as i64).abs() > DJ_JUMP_MS),
            _ => false,
        };
        if restarted {
            self.asked = None;
        }
        self.state = Some(s);
        true
    }

    pub fn current(&self) -> Option<&SyncState> {
        self.state.as_ref()
    }

    /// The member pressed Pause (on their own) or Play (rejoin).
    pub fn pause_here(&mut self, on: bool, now: i64) {
        self.paused_here = on;
        if !on {
            self.asked = None;
            self.settle_until = now;
            self.last_seek = None;
        }
    }

    /// What to do now, at service time `now`, with the player as `r` says.
    pub fn step(&mut self, now: i64, r: &Report) -> Vec<Action> {
        let mut out = Vec::new();
        let Some(state) = self.state.clone() else { return out };
        // What follows on, loaded ahead (only when it changes). Nothing while the DJ repeats one song: the list after it
        // is not where they are going.
        let next = state.next.first().filter(|_| state.repeat != REPEAT_ONE).cloned();
        let next_id = next.as_ref().map(|n| n.id.clone());
        if self.next_sent.as_ref() != Some(&next_id) {
            self.next_sent = Some(next_id);
            out.push(Action::Next(next));
        }
        let Some(a) = state.now.as_ref() else {
            if r.playing && !self.paused_here {
                out.push(Action::Pause);
            }
            return out;
        };
        if self.paused_here {
            if r.playing {
                out.push(Action::Pause);
            }
            self.last_offset = None;
            return out;
        }
        let target = a.position_at(now);
        // The player went on to the next song by itself (the song ended a moment before the DJ's did, or the DJ's new anchor
        // is still on its way): that is where the DJ is going, so it is given a moment instead of being sent back.
        if state.repeat != REPEAT_ONE && r.song.is_some() && r.song.as_deref() != Some(a.song.id.as_str()) && state.next.first().is_some_and(|n| Some(n.id.as_str()) == r.song.as_deref()) {
            let since = *self.moved_on.get_or_insert(now);
            if now - since < MOVED_ON_WAIT_MS {
                self.last_offset = None;
                return out;
            }
        } else {
            self.moved_on = None;
        }
        // Both at the end of the DJ's song, the DJ paused there: nothing to load.
        if r.song.is_none() && !a.playing && a.song.duration_ms > 0 && target >= a.song.duration_ms as i64 - LARGE_MS {
            self.last_offset = None;
            return out;
        }
        if r.song.as_deref() != Some(a.song.id.as_str()) {
            // Another song: ask for it once (a newer one replaces what is loading: fast skips never queue up), and again only
            // if it has not started after a while.
            let due = match &self.asked {
                Some((id, at)) => id != &a.song.id || now - at >= LOAD_RETRY_MS,
                None => true,
            };
            if due {
                self.asked = Some((a.song.id.clone(), now));
                self.settle_until = now + SETTLE_MS;
                self.held_since = None;
                let lead = if a.playing { self.load_lag } else { 0 };
                out.push(Action::Load { song: a.song.clone(), start_ms: (target + lead).max(0) as u64, play: a.playing });
            }
            self.last_offset = None;
            return out;
        }
        if self.asked.as_ref().is_some_and(|(id, _)| id == &a.song.id) {
            // It started, late by however long loading took: that is put right at once, with one seek.
            self.asked = None;
            self.started = true;
        }
        if a.playing != r.playing {
            out.push(if a.playing { Action::Play } else { Action::Pause });
            if a.playing {
                self.settle_until = now + SETTLE_MS;
            }
        }
        let diff = r.position_ms - target;
        self.last_offset = Some(diff);
        if !r.can_seek {
            return out;
        }
        if self.started {
            self.started = false;
            // How late it started teaches the lead for the next song (not a start the player could not make part-way,
            // which is seconds off).
            if a.playing && diff.abs() < LARGE_MS {
                self.load_lag = (self.load_lag - diff / 2).clamp(0, 3_000);
            }
            if diff.abs() >= DEAD_ZONE_MS {
                out.push(self.seek(now, target));
            }
            return out;
        }
        if now < self.settle_until {
            return out;
        }
        if std::mem::take(&mut self.check_seek) {
            // Where the last seek really landed teaches how far to aim ahead next time (a seek takes a moment).
            // (Not from a seek that stalled or was refused, which lands seconds off.)
            if diff.abs() < LARGE_MS {
                self.bias = (self.bias - diff / 2).clamp(-LARGE_MS, LARGE_MS);
            }
        }
        let wants = if diff.abs() < DEAD_ZONE_MS {
            self.held_since = None;
            false
        } else if diff.abs() < LARGE_MS && a.playing {
            let since = *self.held_since.get_or_insert(now);
            now - since >= HOLD_MS
        } else {
            true
        };
        if wants && self.last_seek.is_none_or(|at| now - at >= SEEK_GAP_MS) {
            out.push(self.seek(now, target));
        }
        out
    }

    fn seek(&mut self, now: i64, target: i64) -> Action {
        self.last_seek = Some(now);
        self.settle_until = now + SETTLE_MS;
        self.held_since = None;
        self.check_seek = true;
        Action::Seek((target + self.bias).max(0) as u64)
    }
}

// ---------------------------------------------------------------- the DJ

/// What the DJ's player and queue are, read every tick.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DjReport {
    pub song: Option<PartySong>,
    /// A song is on that cannot be shared (a file of the DJ's device); `song` is then `None`.
    pub local: bool,
    pub position_ms: i64,
    pub playing: bool,
    pub next: Vec<PartySong>,
    pub repeat: u8,
    pub shuffle: bool,
    pub permissions: Permissions,
    pub suggestions: Vec<Suggestion>,
    pub answers: Vec<Answer>,
}

/// [`SyncState::repeat`] while one song is repeated.
pub const REPEAT_ONE: u8 = 2;

/// The DJ's side: writes a new state when something changes, and a fresh anchor every `DJ_BEAT_MS`.
#[derive(Clone, Debug, Default)]
pub struct Writer {
    sent: Option<(SyncState, i64)>,
    adopted: Adopted,
}

/// How far a new DJ has got after taking over.
#[derive(Clone, Debug, Default, PartialEq)]
enum Adopted {
    /// Nothing to wait for: what the player does is what the party hears.
    #[default]
    No,
    /// Taken over, their player not yet looked at.
    Fresh,
    /// Their player was somewhere else (this song, playing or not): the party goes on as it was until they do something.
    Waiting(Option<String>, bool),
}

impl Writer {
    /// Take over from what the party already says (a handover): nothing is written until something really changes.
    pub fn adopt(&mut self, s: &SyncState, now: i64) {
        self.sent = Some((s.clone(), now));
        self.adopted = Adopted::Fresh;
    }

    pub fn forget(&mut self) {
        self.sent = None;
        self.adopted = Adopted::No;
    }

    /// The state to send now, if any.
    pub fn step(&mut self, me: &str, now: i64, r: &DjReport) -> Option<SyncState> {
        let anchor = r.song.as_ref().map(|s| Anchor { song: s.clone(), playing: r.playing, position_ms: r.position_ms.max(0) as u64, at_ms: now });
        let next: Vec<PartySong> = r.next.iter().take(NEXT_SHARED).cloned().collect();
        let dj_local = r.song.is_none() && r.local;
        // A handover sends nothing to anyone's player: a new DJ whose own is elsewhere (paused, say) keeps the party's
        // state going, under their name, until they do something.
        if self.adopted != Adopted::No {
            let here = (r.song.as_ref().map(|s| s.id.clone()), r.playing);
            let old = self.sent.as_ref().and_then(|(s, _)| s.now.as_ref());
            let in_step = here == (old.map(|o| o.song.id.clone()), old.is_some_and(|o| o.playing));
            // Once the song the party was on is over, there is nothing left to keep going.
            let over = old.is_some_and(|o| o.song.duration_ms > 0 && o.position_at(now) >= o.song.duration_ms as i64);
            match &self.adopted {
                _ if in_step || over => self.adopted = Adopted::No,
                Adopted::Waiting(song, playing) if (song, *playing) != (&here.0, here.1) => self.adopted = Adopted::No,
                _ => {
                    self.adopted = Adopted::Waiting(here.0, here.1);
                    let (old, at) = self.sent.as_ref()?;
                    if old.dj == me && now - at < DJ_BEAT_MS {
                        return None;
                    }
                    let mut kept = old.clone();
                    kept.dj = me.to_string();
                    kept.revision = 0;
                    self.sent = Some((kept.clone(), now));
                    return Some(kept);
                }
            }
        }
        let fresh = SyncState { revision: 0, dj: me.to_string(), now: anchor.clone(), dj_local, next, repeat: r.repeat, shuffle: r.shuffle, permissions: r.permissions.clone(), suggestions: r.suggestions.clone(), answers: r.answers.clone() };
        let send = match &self.sent {
            None => true,
            Some((old, at)) => {
                let moved = match (&old.now, &anchor) {
                    (Some(o), Some(n)) => o.song.id != n.song.id || o.playing != n.playing || (o.position_at(now) - n.position_ms as i64).abs() > DJ_JUMP_MS,
                    (None, None) => false,
                    _ => true,
                };
                moved || old.dj_local != fresh.dj_local || old.next.iter().map(|s| &s.id).ne(fresh.next.iter().map(|s| &s.id)) || old.repeat != fresh.repeat || old.shuffle != fresh.shuffle || old.dj != fresh.dj || old.permissions != fresh.permissions || old.suggestions != fresh.suggestions || old.answers != fresh.answers || now - at >= DJ_BEAT_MS
            }
        };
        if !send {
            return None;
        }
        self.sent = Some((fresh.clone(), now));
        Some(fresh)
    }
}

#[cfg(test)]
mod tests;
