//! Sound outputs and the audio player that plays on them.

use super::*;

impl App {
    /// Debug builds: VIZAMBA_DEBUG_OUTPUT=play,pick:<part of an output's name>,open,pick:<..> does those things one after
    /// another, one at each look at the outputs, for checking the output button without a pointer.
    #[cfg(debug_assertions)]
    pub(super) fn debug_output_steps(&mut self) {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static STEP: AtomicUsize = AtomicUsize::new(0);
        let Ok(v) = std::env::var("VIZAMBA_DEBUG_OUTPUT") else { return };
        let steps: Vec<&str> = v.split(',').collect();
        let Some(step) = steps.get(STEP.load(Ordering::Relaxed)).copied() else { return };
        let done = match step {
            "play" if !self.local_songs.is_empty() => {
                self.play_local(0, false);
                true
            }
            "open" if self.playing_local() => {
                self.update_inner(Message::Devices(devices_view::Msg::OpenOutputs));
                true
            }
            "close" => {
                self.devices.menu = None;
                true
            }
            other => match other.strip_prefix("pick:") {
                Some(part) if self.playing_local() => {
                    let found = self.prefs.outputs.iter().find(|(id, o)| self.outputs_here.contains(*id) && o.name.contains(part)).map(|(id, _)| id.clone());
                    if let Some(id) = found {
                        self.update_inner(Message::PickOutput(id));
                    }
                    true
                }
                _ => false,
            },
        };
        if done {
            STEP.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Has the output the user chose in Vizamba gone from the system's list?
    pub(super) fn pick_gone(&self, seen: &vizamba_audio::Seen) -> bool {
        self.output_pick.as_ref().is_some_and(|pick| !seen.all.iter().any(|f| &f.id == pick))
    }

    /// Send Vizamba's sound to output `id`. Choosing the output the system plays to means the system's choice again
    /// (Vizamba follows it). It never changes the system's default, and it is not "the output device changed".
    pub(super) fn pick_output(&mut self, id: String) {
        if !self.outputs_here.contains(&id) {
            return; // gone since the list was drawn
        }
        let pick = (self.output_system.as_ref() != Some(&id)).then(|| id.clone());
        if self.output_id.as_ref() == Some(&id) && self.output_pick == pick {
            return;
        }
        self.output_pick = pick;
        self.output_id = Some(id.clone());
        self.apply_sound();
        let name = self.prefs.outputs.get(&id).map(|o| o.name.clone()).unwrap_or_default();
        self.output_notice = self.player.is_some().then(|| i18n::trf("Playing on {}.", &[name]));
        self.reopen_player();
    }

    /// A new player on the output that is meant now, carrying on where the old one was.
    pub(super) fn reopen_player(&mut self) {
        if let Some(p) = &self.player {
            self.device_resume = Some((self.queue.current(), p.position(), self.paused || self.finished));
            self.player = None;
            self.device_judged = true;
            self.device_retry_ms = 0;
            self.recover_lost_device();
        }
    }

    /// The output device went away (headphones unplugged, the default output changed): make a new player on the
    /// device that is the default now and carry on where it stopped. Tried every `DEVICE_RETRY_MS` until a device is there.
    pub(super) fn recover_lost_device(&mut self) {
        if let Some(p) = &self.player {
            if !p.device_lost() {
                // (A play pressed meanwhile made a player: the one still being opened is not wanted.)
                self.player_opening = None;
                return;
            }
            let first = self.device_resume.is_none();
            self.device_resume = Some((self.queue.current(), p.position(), self.paused || self.finished));
            self.player = None; // its stream is dead; dropping it stops its decoder
            if first {
                // Gone, or the sound only moved to another output? The look every few seconds is too old to tell, so the
                // system is asked now, and the new player waits for the answer.
                self.device_was_playing = !(self.paused || self.finished);
                self.device_judged = false;
                self.spawn(async { Message::LostOutputSeen(tokio::task::spawn_blocking(vizamba_audio::outputs).await.unwrap_or_default()) });
            }
        }
        if !self.device_judged {
            return;
        }
        let Some((entry, at, was_paused)) = self.device_resume else {
            self.player_opening = None;
            return;
        };
        // A sound system that just lost a device can be slow to open one: that happens off the window's thread.
        match self.player_opening.as_ref().map(|(_, answer)| answer.try_recv()) {
            Some(Err(std::sync::mpsc::TryRecvError::Empty)) => return,
            Some(answer) => {
                let asked = self.player_opening.take().map(|(pick, _)| pick);
                // (An output chosen meanwhile is opened at the next look.)
                if let (Ok(opened), true) = (answer, asked == Some(self.output_pick.clone())) {
                    self.take_player(opened);
                }
            }
            None => {
                if now_ms().saturating_sub(self.device_retry_ms) >= DEVICE_RETRY_MS {
                    self.device_retry_ms = now_ms();
                    let pick = self.output_pick.clone();
                    self.player_opening = Some((pick.clone(), open_in_background(pick)));
                }
                return;
            }
        }
        let Some(p) = &self.player else { return }; // no device yet: tried again later
        self.device_resume = None;
        // What the user chose during the gap counts (a pause pressed while there was no sound stays a pause).
        let paused = self.paused || (was_paused && self.finished);
        if let Some(track) = entry.and_then(|id| self.queue.get(id)).cloned() {
            p.play_from(track, at);
            p.set_paused(paused);
            if let Some(words) = self.output_notice.take() {
                self.notify_auto(words);
            } else if !paused && !was_paused {
                self.notify_auto(i18n::tr("Playing on the sound device in use now."));
            }
        }
        self.preload_next();
    }

    /// The sound left the output it went to: pause or go on as the settings say, and tell the user. Unplugged (the old
    /// output is gone) pauses unless "Pause when the output goes away" is off; a change to another output that exists
    /// pauses only when "When the output device changes" says Pause.
    pub(super) fn after_output_moved(&mut self, how: vizamba_audio::Moved, playing: bool) {
        use vizamba_audio::Moved;
        let pause = match how {
            Moved::Same => false,
            Moved::Unplugged => !self.keep_playing_on_device_loss,
            Moved::Changed => self.prefs.pause_on_output_change,
        };
        if pause {
            self.paused = true;
            if let Some(p) = &self.player {
                p.set_paused(true);
            }
        }
        if !playing {
            return;
        }
        match (how, pause) {
            (Moved::Unplugged, true) => self.notify_auto(i18n::tr("The sound device was disconnected, so playback was paused.")),
            (Moved::Unplugged, false) if self.player.is_none() => self.notify_auto(i18n::tr("The sound device was disconnected. Vizamba goes on when one is available.")),
            (Moved::Changed, true) => self.notify_auto(i18n::tr("The sound moved to another output, so playback was paused.")),
            _ => {}
        }
    }

    /// Create the audio output if there is none yet.
    /// Is something being played that Pause would stop? Not while paused, finished, or between two songs (then it is Play).
    pub(super) fn shows_pause(&self) -> bool {
        !(self.paused || self.finished) && self.waiting.is_none()
    }

    /// What the player bar's and the small window's button shows. With no output or no current song there is nothing to pause
    /// (signing in opens the output before anything plays); while a lost output is being replaced, playback is still meant
    /// to go on.
    pub(super) fn button_shows_pause(&self) -> bool {
        (((self.player.is_some() || self.cast_active()) && self.queue.current().is_some()) || self.device_resume.is_some()) && self.shows_pause()
    }

    /// Start the next song now instead of waiting out the pause between songs.
    pub(super) fn skip_wait(&mut self) {
        if let Some(p) = &self.player {
            p.skip_wait();
            p.set_paused(false);
        }
        self.paused = false;
        self.waiting = None;
    }

    /// Stop the countdown of the pause between songs where it is.
    pub(super) fn hold_wait(&mut self) {
        if let Some(p) = &self.player {
            p.set_paused(true);
            self.paused = true;
        }
    }

    pub(super) fn apply_transition(&self) {
        if let Some(p) = &self.player {
            let (mode, secs) = CROSSFADE_OPTIONS[self.sound().crossfade.min(CROSSFADE_OPTIONS.len() - 1)];
            p.set_crossfade(Duration::from_secs(secs as u64), mode);
        }
    }

    pub(super) fn set_gap(&mut self, ms: u32) {
        self.gap_ms = ms.min(GAP_MAX_MS);
        self.apply_gap();
    }

    /// Applies what was typed in the volume percentage (a number from 0 to 100, more is 100, a "%" after it is fine); anything
    /// else leaves the volume as it was.
    pub(super) fn apply_volume_edit(&mut self) {
        if let Some(percent) = self.volume_edit.take().and_then(|typed| parse_percent(&typed)) {
            if percent != (self.volume * 100.0).round() as u32 {
                self.update_inner(Message::Volume(percent as f32 / 100.0));
            }
        }
    }

    pub(super) fn ensure_player(&mut self) {
        if self.player.is_none() {
            let opened = open_player(self.output_pick.clone());
            self.take_player(opened);
        }
    }

    /// Put an opened player in use, and say what had to be given up to open it.
    fn take_player(&mut self, opened: Opened) {
        if opened.pick_failed {
            self.output_pick = None;
            self.output_id = self.output_system.clone();
            // While a player is being replaced the notice waits for it (the generic "Playing on…" would hide this one).
            let words = i18n::tr("That output could not be used, so Vizamba uses the system's.");
            if self.device_resume.is_some() {
                self.output_notice = Some(words.to_string());
            } else {
                self.output_notice = None;
                self.notify_auto(words);
            }
        }
        match opened.player {
            Ok(p) => {
                p.set_volume(self.engine_volume());
                p.set_replay_gain_unknown(REPLAYGAIN_UNKNOWN_DB);
                self.player = Some(p);
                self.apply_sound();
            }
            Err(e) => self.error = Some(e),
        }
    }
}

/// What came of opening a player: it (or why not), and whether the chosen output had to be given up.
pub(super) struct Opened {
    player: std::result::Result<Player, String>,
    pick_failed: bool,
}

/// Open the chosen output, or the system's: an output that cannot be opened is as good as gone.
fn open_player(pick: Option<String>) -> Opened {
    let mut pick_failed = false;
    let player = match pick {
        Some(id) => Player::new_on(Some(&id)).or_else(|e| {
            log::warn!("the chosen output {id} could not be opened: {e:#}");
            pick_failed = true;
            Player::new()
        }),
        None => Player::new(),
    };
    Opened { player: player.map_err(|e| format!("audio: {e:#}")), pick_failed }
}

type Wanted = (Option<String>, std::sync::mpsc::Sender<Opened>);

/// Ask for a player and take the answer later. They are all opened on one thread that stays for the life of the program:
/// on Windows what an output is made of belongs to the thread that opened it, so that thread must not end.
fn open_in_background(pick: Option<String>) -> std::sync::mpsc::Receiver<Opened> {
    static OPENER: std::sync::OnceLock<std::sync::mpsc::Sender<Wanted>> = std::sync::OnceLock::new();
    let opener = OPENER.get_or_init(|| {
        let (ask, asked) = std::sync::mpsc::channel::<Wanted>();
        std::thread::spawn(move || {
            for (pick, answer) in asked {
                let _ = answer.send(open_player(pick));
            }
        });
        ask
    });
    let (send, answer) = std::sync::mpsc::channel();
    let _ = opener.send((pick, send));
    answer
}
