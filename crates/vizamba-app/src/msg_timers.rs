//! Messages that come by the clock: the tick and the frames.

use super::*;

impl App {
    pub(super) fn on_clock(&mut self, msg: Message) {
        match msg {
            Message::Tick => {
                // The first run of a newer version says so, once (an install that never noted its version says nothing).
                // It is noted here, after the settings were read, so the change is seen and saved.
                if self.prefs.ran_version != APP_VERSION {
                    let updated = !self.prefs.ran_version.is_empty();
                    self.prefs.ran_version = APP_VERSION.to_string();
                    if updated {
                        self.notify(i18n::trf("Vizamba was updated to version {}.", &[APP_VERSION.to_string()]));
                    }
                }
                self.settle_presses(std::time::Instant::now());
                self.radio_step();
                self.home_tick();
                self.full_cover_tick();
                self.sync_notes();
                // A library sync the settings ask for while the program stays open.
                if now_ms().saturating_sub(self.sync_checked_ms) >= SYNC_CHECK_MS {
                    self.sync_checked_ms = now_ms();
                    self.auto_sync_check();
                }
                if let Some(snap) = self.fq_follow.take() {
                    if self.lyrics_full && self.lyric_full_queue {
                        let y = self.full_queue_target();
                        if snap {
                            self.fq_detached = false;
                            self.fq_anim = None;
                            self.fq_scroll = y;
                            self.fq_cmd = y;
                            self.tasks.push(iced::widget::operation::scroll_to(full_queue_scroll_id(), scrollable::AbsoluteOffset { x: 0.0, y }));
                        } else if (y - self.fq_scroll).abs() > 0.5 {
                            self.fq_anim = Some((self.fq_scroll, y, 0.0));
                        }
                    }
                }
                // The queue never stays scrolled past its end (a shorter list, or a taller view).
                self.qscroll = self.qscroll.clamp(0.0, self.queue_max_scroll());
                if let Some((id, at, since)) = self.pending_seek {
                    let ready = self.player.as_ref().is_some_and(|p| p.current_id() == Some(id) && p.duration().is_some());
                    if ready {
                        if let Some(p) = &self.player {
                            p.seek(Duration::from_millis(at as u64));
                        }
                        self.position = at as f64 / 1000.0;
                        self.media_dirty = 3;
                        let title = self.queue.meta(id).map(|m| m.title.clone()).unwrap_or_default();
                        self.notify(i18n::trf("Playing “{}” from {}.", &[title, mmss((at / 1000) as u32)]));
                        self.pending_seek = None;
                    } else if now_ms().saturating_sub(since) > 20_000 || self.queue.current() != Some(id) {
                        self.pending_seek = None;
                    }
                }
                self.lyrics_index_step();
                self.ensure_activity_client();
                self.activity_step();
                self.activity_push_step();
                self.party_engine_step();
                self.devices_step();
                self.cast_step();
                self.activity_social_step();
                self.mixes_step();
                if !self.update_looked {
                    self.load_lyrics_index();
                    if self.local_folder.is_some() {
                        self.start_local_scan(false);
                    }
                    self.update_looked = true;
                    self.update_inner(Message::CheckUpdate(false));
                }
                // The overflow menu only lives while something is hidden in it.
                if self.bar_hidden.get() == 0 {
                    self.bar_more = None;
                }
                self.fill_resume();
                // A member who is let go (also by a party the service stopped confirming) gets their repeat back.
                if self.repeat_before_party.is_some() && !self.follows_dj() {
                    self.restore_repeat();
                }
                // The question about leaving goes once the choices are settled on the page itself.
                if self.notice_leave.is_some() && self.holding_page().is_none() {
                    self.notice_leave = None;
                    self.notice = None;
                }
                if self.notice.is_none() {
                    self.notice_hover = false;
                } else if self.notice_hover || self.notice_held() {
                    // The pointer is on the notice: it stays, and its time starts again when the pointer leaves.
                    if let Some((_, at)) = &mut self.notice {
                        *at = now_ms();
                    }
                }
                let life = self.notice_life();
                if !self.notice_hover && !self.notice_held() && self.notice.as_ref().is_some_and(|(_, at)| now_ms().saturating_sub(*at) >= life) {
                    self.notice = None;
                }
                if self.pin_notice.as_ref().is_some_and(|(_, _, at)| now_ms().saturating_sub(*at) >= motion::NOTICE.as_millis() as u64) {
                    self.pin_notice = None;
                }
                self.show_deferred_notice();
                if let Some((since, false)) = self.vol_press {
                    if now_ms().saturating_sub(since) >= motion::HOLD.as_millis() as u64 {
                        // Held: the boost turns on (or off again).
                        self.vol_press = Some((since, true));
                        self.boost = !self.boost;
                        self.muted = false;
                        self.apply_volume();
                    }
                }
                if let Some(id) = self.queue.current() {
                    let due = self.lyrics_tries.get(&id).is_none_or(|(at, _)| now_ms() >= *at);
                    if !self.lyrics_requested.contains(&id) && due {
                        self.request_lyrics(id);
                    }
                }
                self.maybe_save();
                self.save_queue();
                // The accent follows the cover of what is playing.
                self.accent_target = self
                    .queue
                    .current()
                    .and_then(|id| self.queue.meta(id))
                    .and_then(|m| m.cover_art.as_ref())
                    .and_then(|c| self.cover_accents.get(c))
                    .filter(|_| self.accent_from_cover)
                    .copied()
                    .map(on_theme)
                    .unwrap_or_else(default_accent);
                // A held Space becomes fast-forward after a short moment.
                if let (Some(t), false) = (self.hold_started, self.fast) {
                    if t.elapsed() > HOLD_AFTER {
                        self.fast = true;
                        if let Some(p) = &self.player {
                            p.set_fast(true);
                        }
                    }
                }
                // Results of background work (server answers, finished downloads).
                while let Ok(msg) = self.inbox.try_recv() {
                    let listed = self.listed_before(&msg);
                    self.update_inner(msg);
                    if let Some(listed) = listed {
                        self.note_gap(listed);
                    }
                }
                self.recover_lost_device();
                self.look_for_output();
                // A file of this device takes the bar's devices button away, and its list with it.
                if self.devices.menu.as_ref().is_some_and(|m| m.is_stale(!self.devices_button_wanted())) {
                    self.devices.menu = None;
                }
                // While a speaker or screen plays, this computer's player is silent and has nothing to say.
                let events = if self.cast_active() {
                    Vec::new()
                } else {
                    let Some(p) = &self.player else { return };
                    p.poll_events()
                };
                let mut ended = false;
                let mut changed = None;
                let mut failed = Vec::new();
                for e in events {
                    match e {
                        Event::TrackChanged { id } => {
                            changed = Some(id);
                            self.finished = false;
                        }
                        Event::Finished => {
                            self.finished = true;
                            ended = true;
                        }
                        Event::OpenFailed { id, reason } => failed.push((id, reason)),
                        Event::CutShort { id, path, reason } => self.cut_short(id, &path, &reason),
                    }
                }
                if let Some(id) = changed {
                    self.queue.set_current(id);
                    self.song_started(id);
                    self.preload_next();
                }
                for (id, reason) in failed {
                    self.skip_unopenable(id, &reason);
                }
                // "Stop after this song": it ended, and the next one is made ready, paused.
                if ended && self.stop_after {
                    self.stop_after = false;
                    if let Some(next) = self.queue.peek_next(false) {
                        self.start_at = Some((0, false));
                        self.play_entry(next);
                    }
                }
                if !self.cast_follow() {
                    let Some(p) = &self.player else { return };
                    self.position = p.position().as_secs_f64();
                    self.duration = p.duration().map_or(0.0, |d| d.as_secs_f64());
                    self.paused = p.is_paused();
                    self.waiting = p.waiting().map(|left| left.as_secs_f64().ceil().max(1.0) as u32);
                }
                self.sync_media();
                self.sync_thumbbar();
                self.sync_tray();
                // The listening clock for scrobbling, and a retry of plays that failed to send.
                let dt = self.last_tick.elapsed().as_secs_f64().min(1.0);
                self.last_tick = Instant::now();
                // The pause between songs is not listening.
                let actions = self.scrobbler.tick(dt, self.shows_pause(), self.duration);
                self.record_plays(&actions);
                self.report(actions);
                if !self.scrobble_retry.is_empty() && self.last_retry.elapsed() > Duration::from_secs(60) {
                    self.last_retry = Instant::now();
                    // Stay on the list until the server confirms each one.
                    let again: Vec<Scrobble> = self.scrobble_retry.iter().map(|(id, at)| Scrobble::Submit(id.clone(), *at)).collect();
                    self.report(again);
                }
            }
            Message::Frame(now) => {
                let dt = self.last_frame.map_or(0.016, |l| now.duration_since(l).as_secs_f32()).min(0.05);
                self.last_frame = Some(now);
                // With Animations off a movement between states is at its goal on this frame. What shows the music, and
                // the scrolling that follows the pointer, keep the real time (`dt`).
                let move_dt = if self.animations { dt } else { 1.0e3 };
                // The back arrow slides in beside the title (and out again).
                let want = self.sub_page_open() as u8 as f32;
                let step = move_dt / motion::TITLE.as_secs_f32();
                self.back_t = toward(self.back_t, want, step);
                // Auto-scroll: the further the pointer is from where it started, the faster the page moves.
                if let Some(anchor) = self.autoscroll {
                    let dy = self.cursor.y - anchor.y;
                    let beyond = dy.abs() - space::M;
                    if beyond > 0.0 {
                        let speed = beyond * motion::AUTOSCROLL_GAIN * dy.signum(); // pixels per second
                        self.tasks.push(iced::widget::operation::scroll_by(page_scroll_id(), scrollable::AbsoluteOffset { x: 0.0, y: speed * dt }));
                    }
                }
                // Focus mode: the drop box glides to the place under the pointer, and cards slide.
                if self.home_drag.is_some() {
                    let target = self.home_over.and_then(|i| self.focus_slot(i as f32));
                    self.home_zone = target.map(|t| self.home_zone.map_or(t, |z| lerp_rect(z, t, 1.0 - (-move_dt * motion::GLIDE_RATE).exp())));
                }
                if let Some((_, t)) = &mut self.home_anim {
                    *t += move_dt / motion::DRAG.as_secs_f32();
                    if *t >= 1.0 {
                        self.home_anim = None;
                    }
                }
                // Carousels slide to the selected item in a fixed time.
                for i in 0..self.carousel_t.len() {
                    if self.carousel_press.as_ref().is_some_and(|p| p.moved && p.which.index() == i) {
                        continue; // being dragged
                    }
                    if self.carousel_t[i] < 1.0 {
                        self.carousel_t[i] = (self.carousel_t[i] + move_dt / motion::CAROUSEL.as_secs_f32()).min(1.0);
                        let eased = ease_in_out(self.carousel_t[i]);
                        self.carousel_pos[i] = self.carousel_from[i] + (self.carousel_sel[i] as f32 - self.carousel_from[i]) * eased;
                    } else {
                        self.carousel_pos[i] = self.carousel_sel[i] as f32;
                    }
                }
                if self.popup_t < 1.0 {
                    self.popup_t = (self.popup_t + move_dt / motion::ENTER.as_secs_f32()).min(1.0);
                }
                self.step_visualizer(dt);
                if self.lyric_menu.is_some() {
                    self.sample_t = (self.sample_t + dt / motion::SAMPLE.as_secs_f32()) % 1.0;
                }
                // Hover bars: a fixed-length ease in and out.
                let goal = if self.scrub_hover { 1.0 } else { 0.0 };
                let step = move_dt / motion::STATE.as_secs_f32();
                self.hover_t = toward(self.hover_t, goal, step);
                let logo_goal = if self.logo_hover { 1.0 } else { 0.0 };
                self.logo_t = toward(self.logo_t, logo_goal, step);
                if let Some((gx, gy)) = self.dock_goal {
                    let k = (move_dt / motion::STATE.as_secs_f32() * 1.5).min(1.0);
                    self.dock_fx += (gx - self.dock_fx) * k;
                    self.dock_fy += (gy - self.dock_fy) * k;
                    if (gx - self.dock_fx).abs() < 0.002 && (gy - self.dock_fy).abs() < 0.002 {
                        (self.dock_fx, self.dock_fy) = (gx, gy);
                        self.dock_goal = None;
                    }
                }
                // While its widget is open the shortcut stays where it is.
                let shift_goal = if self.dock_open && self.dock_available() { self.dock_shift } else if self.dock_press.is_some_and(|d| d.dragging) { iced::Vector::ZERO } else { self.dock_avoid.shift.get() };
                let k = (move_dt / motion::STATE.as_secs_f32() * 1.5).min(1.0);
                self.dock_shift = if (shift_goal.x - self.dock_shift.x).abs() < 0.3 && (shift_goal.y - self.dock_shift.y).abs() < 0.3 { shift_goal } else { self.dock_shift + (shift_goal - self.dock_shift) * k };
                let hide_goal = if self.dock_open && self.dock_auto_hide && self.dock_available() { 1.0 } else { 0.0 };
                let fade_goal = if self.dock_on_page() { 1.0 } else { 0.0 };
                self.dock_fade = toward(self.dock_fade, fade_goal, step);
                self.dock_hide_t = toward(self.dock_hide_t, hide_goal, step);
                let dock_goal = self.dock_hover_goal();
                self.dock_t = toward(self.dock_t, dock_goal, step);
                let tab_goal = self.fq_tab_goal();
                self.fq_tab_t = toward(self.fq_tab_t, tab_goal, step);
                if let Some(a) = &mut self.qanim {
                    a.t += move_dt / a.dur;
                    if a.t >= 1.0 {
                        self.qanim = None;
                    }
                }
                if self.queue_following() {
                    let target = self.queue_follow_target();
                    if self.qslide.is_none_or(|(_, to, _)| (to - target).abs() > 0.5) {
                        self.qslide = ((target - self.qscroll).abs() > 0.5).then_some((self.qscroll, target, 0.0));
                    }
                    if let Some((from, to, t)) = &mut self.qslide {
                        *t += move_dt / motion::FOLLOW.as_secs_f32();
                        self.qscroll = if *t >= 1.0 { *to } else { *from + (*to - *from) * ease_in_out(*t) };
                        if *t >= 1.0 {
                            self.qslide = None;
                        }
                    }
                } else {
                    self.qslide = None;
                }
                if self.fq_drag.is_some() {
                    if let Some(r) = self.fq_rect() {
                        let speed = edge_scroll_speed(self.cursor, r);
                        if speed != 0.0 {
                            self.tasks.push(iced::widget::operation::scroll_by(full_queue_scroll_id(), scrollable::AbsoluteOffset { x: 0.0, y: speed * QUEUE_SCROLL_SPEED * dt }));
                        }
                    }
                    self.fq_zone = self.fq_target().and_then(|t| self.fq_slot(t)).map(|target| {
                        self.fq_zone.map_or(target, |z| lerp_rect(z, target, 1.0 - (-move_dt * motion::GLIDE_RATE).exp()))
                    });
                } else {
                    self.fq_zone = None;
                }
                if let Some((from, to, t)) = &mut self.qwheel_slide {
                    *t += move_dt / motion::WHEEL.as_secs_f32();
                    let e = 1.0 - (1.0 - t.min(1.0)).powi(3);
                    self.qscroll = if *t >= 1.0 { *to } else { *from + (*to - *from) * e };
                    if *t >= 1.0 {
                        self.qwheel_slide = None;
                    }
                }
                if let Some((from, to, t)) = &mut self.fq_anim {
                    *t += move_dt / motion::FOLLOW.as_secs_f32();
                    let y = if *t >= 1.0 { *to } else { *from + (*to - *from) * ease_in_out(*t) };
                    self.fq_cmd = y;
                    self.fq_scroll = y;
                    self.tasks.push(iced::widget::operation::scroll_to(full_queue_scroll_id(), scrollable::AbsoluteOffset { x: 0.0, y }));
                    if *t >= 1.0 {
                        self.fq_anim = None;
                    }
                }
                let open_goal = self.fq_open_goal();
                self.fq_open_t = if !self.animations || !self.lyrics_full { open_goal } else { toward(self.fq_open_t, open_goal, move_dt / motion::DRAG.as_secs_f32()) };
                if let Some(t) = &mut self.fq_swap {
                    *t += move_dt / motion::DRAG.as_secs_f32();
                    if *t >= 1.0 {
                        self.fq_swap = None;
                    }
                }
                if self.lyric_blend < 1.0 {
                    self.lyric_blend = (self.lyric_blend + move_dt / motion::FOLLOW.as_secs_f32()).min(1.0);
                }
                if self.qdrag.is_some() {
                    if let Some(v) = self.queue_view() {
                        // Near the top or bottom edge the list scrolls by itself, faster the closer to
                        // (or the further past) the edge the pointer is.
                        let speed = edge_scroll_speed(self.cursor, v);
                        self.qscroll = (self.qscroll + speed * QUEUE_SCROLL_SPEED * dt).clamp(0.0, self.queue_max_scroll());
                        if speed != 0.0 {
                            self.queue_follow = false;
                        }
                    }
                    // The drop indicator glides to the row the entry would land on.
                    self.qzone = self.queue_target().and_then(|t| self.queue_slot(t)).map(|target| {
                        self.qzone.map_or(target, |z| lerp_rect(z, target, 1.0 - (-move_dt * motion::GLIDE_RATE).exp()))
                    });
                } else {
                    self.qzone = None;
                }
                if let Some(a) = &mut self.anim {
                    a.t += move_dt / a.dur;
                    if a.t >= 1.0 {
                        self.anim = None;
                    }
                }
                // The drop indicator glides toward wherever the drop would land.
                if let Some(item) = self.drag {
                    let now = self.layout.drop_for(item, self.cursor, self.window);
                    if now == self.drop_shown {
                        self.drop_cand = None;
                    } else {
                        match self.drop_cand {
                            Some((c, since)) if c == now => {
                                if since.elapsed() >= motion::HOLD_TARGET {
                                    self.drop_shown = now;
                                    self.drop_cand = None;
                                }
                            }
                            _ => self.drop_cand = Some((now, Instant::now())),
                        }
                    }
                } else {
                    self.drop_shown = None;
                    self.drop_cand = None;
                }
                self.zone = match self.drag {
                    Some(item) => {
                        let landing = match self.drag_gesture(item) {
                            Some((next, _)) => self.gesture_rect(item, &next),
                            None => self.drop_shown.map(|d| self.layout.drop_rect(item, d, self.window)),
                        };
                        self.zone_goal = landing.or_else(|| self.rects().into_iter().find(|(i, _)| *i == item).map(|(_, r)| r));
                        let home = self.rects().into_iter().find(|(i, _)| *i == item).map(|(_, r)| r);
                        landing.or(home).map(|target| self.zone.map_or(target, |z| lerp_rect(z, target, 1.0 - (-move_dt * motion::GLIDE_RATE).exp())))
                    }
                    None => None,
                };
                // The accent glides to its target colour.
                let k = 1.0 - (-move_dt * 4.0).exp();
                let (a, t) = (self.accent, self.accent_target);
                self.accent = if (a.r - t.r).abs() + (a.g - t.g).abs() + (a.b - t.b).abs() < 0.004 {
                    t
                } else {
                    Color { r: a.r + (t.r - a.r) * k, g: a.g + (t.g - a.g) * k, b: a.b + (t.b - a.b) * k, a: 1.0 }
                };
                // Lyrics: glide toward the current line, fast at first, settling softly.
                let target = self.lyric_target();
                let d = target - self.lyric_p;
                // After a long jump (a seek, winding) catch up at once instead of crawling
                // through every line in between.
                if d.abs() > 3.0 {
                    self.lyric_p = target - d.signum() * 2.0;
                }
                let d = target - self.lyric_p;
                self.lyric_p = if d.abs() < 0.002 { target } else { self.lyric_p + d * (1.0 - (-move_dt * 7.0).exp()) };
            }
            _ => debug_assert!(false, "routed to the wrong place"),
        }
    }
}
