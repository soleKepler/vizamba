//! Lyrics: the widget, full screen, the small window and their options.

use iced::widget::column;

use super::*;

/// What a click on the lyrics' note offers, where it offers something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LyricNote {
    /// LRCLIB could not be reached: ask it again.
    Retry,
    /// Nothing was found and LRCLIB is off: open the switch.
    Settings,
}

/// `found`: what is known of the song's lyrics (nothing yet, none, or some).
fn note_offer(found: Option<bool>, looking: bool, failed: bool, local: bool, lrclib: bool, taken: bool) -> Option<LyricNote> {
    match found {
        _ if looking => None,
        Some(true) => None,
        Some(false) if failed => lrclib.then_some(LyricNote::Retry),
        // Still being asked of the server.
        None if !local => None,
        _ => (!lrclib && !taken).then_some(LyricNote::Settings),
    }
}

/// Where lines `high` in all start in a view `area` high: at its top, but beside the cover what is shorter stands in the middle.
fn first_line_y(high: f32, area: f32, beside_cover: bool) -> f32 {
    if beside_cover { ((area - high) / 2.0).max(0.0) } else { 0.0 }
}

impl App {
    /// The song that plays, and what a click on its lyrics' note does.
    pub(super) fn lyric_note(&self) -> Option<(u64, LyricNote)> {
        let id = self.queue.current()?;
        let taken = self.lyrics_key_of(id).is_some_and(|k| lyricsmarks::removed(&self.online_lyrics_dir, &k).any());
        let local = !self.queue.meta(id).is_some_and(|m| m.server_id().is_some());
        let note = note_offer(self.lyrics.get(&id).map(Option::is_some), self.lyrics_online.contains(&id), self.lyrics_online_failed.contains(&id), local, self.online_lrclib, taken)?;
        Some((id, note))
    }

    pub(super) fn lyrics_title(&self) -> Element<'_, Message> {
        match self.queue.current().and_then(|id| self.lyrics_source.get(&id)) {
            Some(source) => tip(label(i18n::tr("Lyrics")), &i18n::trf("From {}", &[source.to_string()])),
            None => label(i18n::tr("Lyrics")).into(),
        }
    }

    pub(super) fn lyrics_widget(&self) -> Element<'_, Message> {
        let (w, h) = self.lyrics_inner().map_or((size::LYRICS_W, 0.0), |r| (r.width, r.height));
        let header = self.widget_header(
            Item::Lyrics,
            row![self.lyrics_title(), Space::new().width(Length::Fill), self.lyrics_sync_button(), self.lyrics_options_button(false)]
                .spacing(space::XS)
                .align_y(Alignment::Center),
        );
        let strip = self.vocal_strip();
        let strip_h = if strip.is_some() { size::DEBUG_STRIP_H + space::XS } else { 0.0 };
        let body_h = (h - size::LYRICS_HEADER_H - strip_h).max(0.0);
        let mut col = column![header, self.lyrics_view(body_h, w, false)];
        if let Some(strip) = strip {
            col = col.push(container(strip).padding(Padding { left: space::L, right: space::L, bottom: space::XS, ..Padding::ZERO }));
        }
        col.into()
    }

    /// Lyrics over the whole window, with the controls kept at the bottom.
    pub(super) fn lyrics_full_view(&self) -> Element<'_, Message> {
        let w = self.window.width;
        let header = container(
            row![
                Space::new().width(Length::Fill),
                if self.full_viz { self.visualizer_pick() } else { self.lyrics_sync_button() },
                self.full_visualizer_button(),
                self.full_queue_button(),
                // The lyrics' options keep their room while the visualizer is up, so the buttons beside them stay put.
                if self.full_viz { Space::new().width(Length::Fixed(size::TARGET)).into() } else { self.lyrics_options_button(true) },
            ]
            .spacing(space::XS)
            .align_y(Alignment::Center),
        )
        .height(Length::Fixed(size::FULLSCREEN_HEADER_H))
        .padding([0.0, space::XL])
        .align_y(Alignment::Center);
        let area = self.full_body_h();
        let open_w = self.full_queue_open_w();
        let queue_open = self.fq_open_t > 0.0 || self.fq_swap.is_some() || self.lyric_full_queue;
        let plan = full_plan(Size::new(w, area), open_w, self.fq_open_t, self.fq_swap, self.lyric_queue_left);
        let (cover_x, cover): (f32, Element<'_, Message>) = match plan.cover.filter(|_| self.full_cover_shown()) {
            Some((x, side)) => (x, self.full_cover_view(side)),
            None => (0.0, Space::new().into()),
        };
        // Without a song there is no cover, and the lyrics' note has the whole room.
        let plan = if self.full_cover_shown() { plan } else { fq_plan(w, open_w, stroke::HAIRLINE, self.fq_open_t, self.fq_swap, self.lyric_queue_left) };
        let cover_y = plan.cover.map_or(0.0, |(_, side)| ((area - side - ui::theme::namebox::WIDE_H) / 2.0).max(0.0));
        fn fixed<'a>(el: Element<'a, Message>, width: f32, area: f32) -> Element<'a, Message> {
            container(el).width(Length::Fixed(width)).height(Length::Fixed(area)).into()
        }
        let at_rest = self.lyric_full_queue && self.fq_open_t >= 1.0 && self.fq_swap.is_none();
        let queue: Element<'_, Message> = if queue_open { fixed(self.full_queue_view(open_w, area), open_w, area) } else { Space::new().into() };
        let body: Element<'_, Message> = stack![
            motion::placed_at(cover_x, cover_y, cover),
            motion::placed_at(plan.lyrics_x, 0.0, fixed(if self.full_viz { self.full_visualizer(plan.lyrics_w, area) } else { self.lyrics_view(area, plan.lyrics_w.max(1.0), true) }, plan.lyrics_w, area)),
            motion::placed_at(plan.queue_x, 0.0, queue),
            motion::placed_at(plan.hair_x, 0.0, fixed(if queue_open { hairline_v() } else { Space::new().into() }, stroke::HAIRLINE, area)),
            if at_rest { self.full_queue_caret(area) } else { Space::new().into() },
        ]
        .width(Length::Fill)
        .height(Length::Fixed(area))
        .into();
        let bar_h = self.layout.bar_total();
        // The player bar as everywhere, with the party's strip along its top while in a party.
        let controls = stack![
            container(self.now_playing_bar(w)).height(Length::Fixed(bar_h)),
            mouse_area(container(Space::new()).width(Length::Fill).height(Length::Fixed(space::XS)))
                .on_press(Message::StartResize(Item::Bar))
                .interaction(mouse::Interaction::ResizingVertically),
        ];
        let page = column![header, body, hairline_h(), controls];
        let glow = self.bar_fill(ui::theme::glow::FILL_BEHIND_WORDS);
        let solid = container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style { background: Some(Background::Color(pal().bg_base)), ..Default::default() });
        // The view comes in over its own ground, which stays put.
        let view = motion::appear(motion::key("full screen"), pal().bg_base, stack![glow, container(page).width(Length::Fill).height(Length::Fill)]).length(motion::PAGE);
        // Clicks must not reach the window underneath.
        mouse_area(stack![solid, view])
            .interaction(mouse::Interaction::Idle)
            .on_press(Message::Noop)
            .into()
    }

    pub(super) fn mini_lyrics_button(&self) -> Element<'_, Message> {
        let on = self.mini_window.is_some();
        tip(
            icon_button(ph::PICTURE_IN_PICTURE, icon_size::M)
                .style(self.bar_look(ghost_button(if on { self.accent } else { pal().text_secondary }, pal().text_primary)))
                .on_press(Message::ToggleMiniLyrics),
            if on { i18n::tr("Close the small lyrics window") } else { i18n::tr("Lyrics in a small window") },
        )
    }

    /// The height of the small window's own title bar (0 when the system draws one).
    pub(super) fn mini_chrome(&self) -> f32 {
        if self.custom_title { size::TITLE_BAR_H + stroke::HAIRLINE } else { 0.0 }
    }

    pub(super) fn mini_lyrics_view(&self) -> Element<'_, Message> {
        mirror::mirrored(self.mini_framed_view())
    }

    pub(super) fn mini_framed_view(&self) -> Element<'_, Message> {
        // With the window's own title bar, the content is what is left below it.
        let chrome = if self.custom_title { size::TITLE_BAR_H + stroke::HAIRLINE } else { 0.0 };
        let (w, h) = (self.mini_size.width, (self.mini_size.height - chrome).max(0.0));
        let (title, artist) = self.queue_entry(self.playing_row());
        let playing = self.button_shows_pause();
        let album_to = self.current_album_link();
        let info = self.arriving_names(
            column![
                clip::clip(self.maybe_link(title.clone(), ty::BODY, true, pal().text_primary, album_to)),
                clip::clip(self.current_artist_el(artist.clone(), ty::CAPTION, self.mini_size.width - 4.0 * size::TARGET - space::XL)),
            ]
            .width(Length::Fill),
        );
        let (drives, may_play) = (!self.follows_dj(), self.may_play());
        let has_next = drives && self.bar_has_next();
        // As in the bar: a Next with nothing to go to says why.
        let next_words = if drives && !has_next { i18n::tr("There is no next song") } else { self.player_words(i18n::tr("Next")) };
        let transport = row![
            tip(icon_button(ph::SKIP_BACK, icon_size::S).style(ghost_button(pal().text_secondary, pal().text_primary)).on_press_maybe(drives.then_some(Message::Previous)), self.player_words(i18n::tr("Previous"))),
            tip(
                icon_button_of(Self::turning_icon(if playing { ph::PAUSE } else { ph::PLAY }, icon_size::M)).style(ghost_button(self.accent, pal().text_primary)).on_press_maybe(may_play.then_some(Message::TogglePause)),
                if !may_play { i18n::tr("The DJ controls the music") } else if playing { i18n::tr("Pause") } else { i18n::tr("Play") },
            ),
            tip(Self::gate(icon_button(ph::SKIP_FORWARD, icon_size::S).style(ghost_button(pal().text_secondary, pal().text_primary)).on_press_maybe(has_next.then_some(Message::Next)), has_next), next_words),
        ]
        .spacing(space::XS)
        .align_y(Alignment::Center);
        let transport = mirror::unmirrored(transport.into());
        let page: Element<'_, Message> = if h < size::MINI_COMPACT_H {
            // Short: the lyrics and the progress line close, and only the song, the artist and
            // the transport stay, in the middle of what room there is.
            container(row![info, transport].spacing(space::M).align_y(Alignment::Center))
                .width(Length::Fill)
                .height(Length::Fill)
                .padding([0.0, space::M])
                .align_y(iced::alignment::Vertical::Center)
                .into()
        } else {
            let header = container(row![info, transport].spacing(space::S).align_y(Alignment::Center))
                .height(Length::Fixed(size::SECTION_HEADER_H))
                .padding([0.0, space::M])
                .align_y(Alignment::Center);
            let total = if self.player.is_some() { self.duration } else { 0.0 };
            let area = (h - size::SECTION_HEADER_H - space::M).max(0.0);
            column![header, self.lyrics_view_in(area, w, false, true), self.scrubber(self.shown_position(), total, space::M, false, false)].into()
        };
        let glow = self.bar_fill(ui::theme::glow::FILL_BEHIND_WORDS);
        let solid = container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style { background: Some(Background::Color(pal().bg_base)), ..Default::default() });
        let content: Element<'_, Message> = stack![solid, glow, container(page).width(Length::Fill).height(Length::Fill)].into();
        if !self.custom_title {
            return content;
        }
        let framed: Element<'_, Message> = column![self.mini_title_bar(), container(content).width(Length::Fill).height(Length::Fill)].into();
        let mut layers = vec![framed];
        layers.extend(Self::resize_strips(w, self.mini_size.height, 2.0 * size::TITLE_BAR_H, Message::MiniEdge));
        stack(layers).width(Length::Fill).height(Length::Fill).into()
    }

    pub(super) fn now_playing_bar(&self, bar_w: f32) -> Element<'_, Message> {
        let avail = self.layout.bar_h;
        // In a party the strip along the bar's top edge says so (and leads to the Party widget); the bar is higher by it
        // (`Layout::bar_strip`), so the controls keep the room they have without a party.
        match self.party_strip(bar_w) {
            Some(strip) => column![strip, self.controls(avail, bar_w, Length::Fill)].into(),
            None => self.controls(avail, bar_w, Length::Fill),
        }
    }

    /// The lyric line that is current now. Before the first line, and for lyrics without times,
    /// no line is (a value below 0).
    pub(super) fn vocal_strip(&self) -> Option<Element<'_, Message>> {
        if !self.debug_vocals {
            return None;
        }
        let id = self.queue.current()?;
        let lines = self.lyrics.get(&id)?.as_ref().map(|l| l.lines.iter().filter_map(|x| x.start_ms).collect()).unwrap_or_default();
        let now_ms = (self.live_position() * 1000.0) as i64;
        let half = ui::theme::lyrics::DEBUG_STRIP_MS as f32 / 2.0;
        let (lo, hi) = (now_ms as f32 - half, now_ms as f32 + half);
        let mut canvas = VocalStrip {
            spans: self.vocals.get(&id).cloned().unwrap_or_default(),
            lines,
            now_ms,
            colour: self.accent,
            score: Vec::new(),
            score_from_ms: 0.0,
            score_step_ms: 0.0,
            chosen: Vec::new(),
            syllables: Vec::new(),
        };
        if let Some(a) = self.aligned.get(&id) {
            if a.fps > 0.0 && !a.p.is_empty() {
                let step = 1000.0 / a.fps;
                let first = ((lo / step).floor().max(0.0)) as usize;
                let last = (((hi / step).ceil()) as usize).min(a.p.len());
                if first < last {
                    canvas.score = a.p[first..last].to_vec();
                    canvas.score_from_ms = first as f32 * step + self.tracks.get(&id).map_or(0.0, |t| t.t0 * 1000.0);
                    canvas.score_step_ms = step;
                }
            }
            for line in a.lines.iter().filter(|l| !l.weak) {
                if line.span.1 as f32 >= lo && line.span.0 as f32 <= hi {
                    canvas.chosen.push((line.span.0 as f32, line.span.1 as f32));
                    canvas.syllables.extend(line.syllables.iter().map(|s| s.0 as f32));
                }
            }
        }
        Some(iced::widget::canvas(canvas).width(Length::Fill).height(Length::Fixed(size::DEBUG_STRIP_H)).into())
    }

    pub(super) fn lyric_target(&self) -> f32 {
        const NONE: f32 = -1.0;
        let Some(id) = self.queue.current() else {
            return NONE; // nothing queued
        };
        match self.lyrics.get(&id) {
            Some(Some(l)) if l.synced => {
                let now_ms = (self.shown_position() * 1000.0) as i64;
                current_lyric_line(&l.lines, now_ms, self.lyric_picked).map_or(NONE, |i| i as f32)
            }
            _ => NONE,
        }
    }

    /// The lines to show: the song's real lyrics, a note when it has none, or the
    /// placeholder text for local files and the demo.
    pub(super) fn lyric_lines(&self) -> Vec<String> {
        // Nothing queued (the demo): the placeholder text. A local file has no lyrics.
        let Some(current) = self.queue.current() else { return vec![i18n::tr("Nothing is playing").to_string()] };
        let taken = self.queue.current().and_then(|id| self.lyrics_key_of(id)).is_some_and(|k| lyricsmarks::removed(&self.online_lyrics_dir, &k).any());
        let none = || if taken { i18n::tr("You took the lyrics off this song. Song info brings them back.").to_string() } else if self.online_lrclib { i18n::tr("No lyrics for this song").to_string() } else { i18n::tr("No lyrics for this song. Settings > Online can look them up.").to_string() };
        let local = !self.queue.meta(current).is_some_and(|m| m.server_id().is_some());
        match self.lyrics.get(&current) {
            Some(Some(l)) => l.lines.iter().map(|x| x.text.clone()).collect(),
            Some(None) if self.lyrics_online.contains(&current) => vec![i18n::tr("Looking for lyrics…").to_string()],
            Some(None) if self.lyrics_online_failed.contains(&current) => vec![i18n::tr("Could not reach LRCLIB").to_string()],
            Some(None) => vec![none()],
            None if self.lyrics_online.contains(&current) => vec![i18n::tr("Looking for lyrics…").to_string()],
            None if local => vec![none()],
            None if self.server.is_none() => vec![i18n::tr("Lyrics need the server").to_string()],
            None => vec![i18n::tr("Loading lyrics…").to_string()],
        }
    }

    pub(super) fn shown_position(&self) -> f64 {
        if self.player.is_some() { self.dragging.unwrap_or(self.position) } else { 0.0 }
    }

    /// Shown while the lyrics have been scrolled away from the song: one click and they follow again.
    pub(super) fn lyrics_sync_button(&self) -> Element<'_, Message> {
        if self.lyric_follow {
            return Space::new().into();
        }
        tip(
            icon_button(ph::ARROWS_IN_LINE_VERTICAL, icon_size::S).style(ghost_button(self.accent, pal().text_primary)).on_press(Message::LyricsSync),
            i18n::tr("Back to the current line"),
        )
    }

    pub(super) fn lyrics_options_button(&self, full: bool) -> Element<'_, Message> {
        let on = self.lyric_menu.is_some();
        tip(
            icon_button(ph::TEXT_AA, icon_size::S).style(ghost_button(if on { self.accent } else { pal().text_secondary }, pal().text_primary)).on_press(Message::LyricsOptions(full)),
            i18n::tr("How the lyrics look"),
        )
    }

    /// The queue beside the full-screen lyrics: on (accent) or off.
    pub(super) fn full_queue_button(&self) -> Element<'_, Message> {
        let on = self.lyric_full_queue;
        tip(
            icon_button(ph::QUEUE, icon_size::S).style(ghost_button(if on { self.accent } else { pal().text_secondary }, pal().text_primary)).on_press(Message::ToggleFullQueue),
            if on { i18n::tr("Hide the queue") } else { i18n::tr("Show the queue") },
        )
    }

    /// Where the full-screen queue's inner edge is (its left edge when it is on the right).
    pub(super) fn fq_edge(&self) -> f32 {
        let w = self.full_queue_w();
        if self.lyric_queue_left { w } else { self.window.width - w }
    }

    /// Where the caret that moves the full-screen queue stands: beside the queue's inner edge, on the lyrics' side, at the middle.
    pub(super) fn fq_caret_rect(&self) -> Rectangle {
        let (edge, t) = (self.fq_edge(), size::TARGET);
        let x = if self.lyric_queue_left { edge + stroke::HAIRLINE + space::XS } else { edge - stroke::HAIRLINE - space::XS - t };
        Rectangle::new(Point::new(x, size::FULLSCREEN_HEADER_H + self.full_body_h() / 2.0 - t / 2.0), Size::new(t, t))
    }

    /// 1 while the pointer is on or near the caret (`size::FQ_CARET_NEAR` around it), else 0.
    pub(super) fn fq_tab_goal(&self) -> f32 {
        if !self.lyrics_full || !self.lyric_full_queue {
            return 0.0;
        }
        let r = self.fq_caret_rect();
        let n = size::FQ_CARET_NEAR;
        let zone = Rectangle::new(Point::new(r.x - n, r.y - n), Size::new(r.width + 2.0 * n, r.height + 2.0 * n));
        if zone.contains(self.cursor) { 1.0 } else { 0.0 }
    }

    pub(super) fn full_queue_caret(&self, area: f32) -> Element<'_, Message> {
        let r = self.fq_caret_rect();
        let ease = self.fq_tab_t * self.fq_tab_t * (3.0 - 2.0 * self.fq_tab_t);
        let (from, to) = (alpha(pal().text_muted, tint::CARET_REST), pal().text_primary);
        let mix = |a: f32, b: f32| a + (b - a) * ease;
        let colour = Color { r: mix(from.r, to.r), g: mix(from.g, to.g), b: mix(from.b, to.b), a: mix(from.a, to.a) };
        // A mirrored window shows the layout's left at the right.
        let (glyph, words) = if self.lyric_queue_left != i18n::is_rtl() { (ph::CARET_RIGHT, i18n::tr("Move the queue to the right")) } else { (ph::CARET_LEFT, i18n::tr("Move the queue to the left")) };
        let caret = tip(icon_button(glyph, icon_size::S).style(ghost_button(colour, pal().text_primary)).on_press(Message::MoveFullQueue), words);
        container(caret).padding(Padding { left: r.x.max(0.0), ..Padding::ZERO }).width(Length::Fill).height(Length::Fixed(area)).align_y(iced::alignment::Vertical::Center).into()
    }

    pub(super) fn lyrics_options_anchor(&self, full: bool) -> Option<Rectangle> {
        let t = size::TARGET;
        if full {
            let x = self.window.width - space::XL - t;
            let y = (size::FULLSCREEN_HEADER_H - t) / 2.0;
            return Some(Rectangle::new(Point::new(x, y), Size::new(t, t)));
        }
        let r = self.lyrics_inner()?;
        let x = r.x + r.width - space::M - t;
        let y = r.y + space::L;
        Some(Rectangle::new(Point::new(x, y), Size::new(t, t)))
    }

    /// The Animations switch, for this program's own movements and for the widgets that time themselves.
    pub(super) fn set_animations(&mut self, on: bool) {
        self.animations = on;
        motion::set_enabled(on);
        if !on {
            (self.leaving, self.leaving_notice, self.leaving_update) = (None, None, None);
            (self.row_gap, self.changelog_shut, self.pins_shut) = (None, None, None);
        }
    }

    /// The Pointer light switch.
    pub(super) fn set_pointer_light(&mut self, on: bool) {
        self.pointer_light = on;
        motion::light::set_enabled(on);
    }

    /// The Pointer light in the accent switch (a theme's own setting also asks for it).
    pub(super) fn set_pointer_accent(&mut self, on: bool) {
        self.pointer_accent = on;
        motion::light::set_accent_wanted(on);
    }

    /// How much of a popup that is coming in can be seen.
    pub(super) fn popup_ease(&self) -> f32 {
        motion::coming(self.popup_t).0
    }

    /// How far below its place it still is.
    pub(super) fn popup_rise(&self) -> f32 {
        motion::coming(self.popup_t).1 * motion::RISE
    }

    pub(super) fn appear<'a>(&self, card: Element<'a, Message>) -> Element<'a, Message> {
        self.appear_sized(card, Length::Fill, Length::Fill)
    }

    /// The same for a card of a known size (a menu): the fade covers just the card, not the
    /// window around it.
    pub(super) fn appear_sized<'a>(&self, card: Element<'a, Message>, width: Length, height: Length) -> Element<'a, Message> {
        veiled(card, alpha(pal().bg_base, 1.0 - self.popup_ease()), width, height)
    }

    pub(super) fn popover<'a>(&self, anchor: Rectangle, card: Element<'a, Message>, card_w: f32, card_h: f32, close: Message) -> Element<'a, Message> {
        let (gap, margin) = (space::XXS, space::XS);
        let right = (self.window.width - (anchor.x + anchor.width)).min(self.window.width - card_w - margin).max(margin);
        let below = anchor.y + anchor.height + gap;
        let above = anchor.y - gap - card_h;
        let top = if below + card_h + margin <= self.window.height {
            below
        } else if above >= margin {
            above
        } else {
            below
        };
        let top = top.clamp(margin, (self.window.height - card_h - margin).max(margin));
        let placed = container(card).width(Length::Fill).height(Length::Fill).align_x(Alignment::End).padding(Padding { top: top + self.popup_rise(), right, ..Padding::ZERO });
        // The backdrop owns the pointer: nothing behind the popover lights up or can be clicked.
        let backdrop = mouse_area(container(Space::new()).width(Length::Fill).height(Length::Fill)).on_press(close.clone()).on_right_press(close).interaction(mouse::Interaction::Idle);
        stack![backdrop, placed].into()
    }

    pub(super) fn lyrics_sample(&self) -> Element<'_, Message> {
        use iced::widget::text::{LineHeight, Wrapping};
        use ui::theme::lyrics as ly;
        let fsize = ly::SIZES[self.lyric_size].0;
        let gap = ly::GAPS[self.lyric_gap].0;
        let line_height = ly::LINE_HEIGHTS[self.lyric_line_height];
        let (now, next) = (i18n::tr("Sing along now"), i18n::tr("Until the light"));
        let progress = (self.sample_t * 1.25).min(1.0);
        let current: Element<'_, Message> = if self.lyric_karaoke {
            let (full, blend) = sweep_weights(now.chars().count(), progress, ly::FEATHER_CHARS);
            let at = |k: usize| now.char_indices().nth(k).map_or(now.len(), |(b, _)| b);
            let mut spans: Vec<iced::widget::text::Span<'_, ()>> = vec![iced::widget::span(now[..at(full)].to_string()).color(self.accent)];
            for (k, w) in blend.iter().enumerate() {
                spans.push(iced::widget::span(now[at(full + k)..at(full + k + 1)].to_string()).color(mix_colour(pal().text_primary, self.accent, *w)));
            }
            spans.push(iced::widget::span(now[at(full + blend.len())..].to_string()).color(pal().text_primary));
            iced::widget::rich_text(spans).size(fsize).line_height(LineHeight::Relative(line_height)).wrapping(Wrapping::None).font(body_bold()).into()
        } else {
            text(now).size(fsize).color(self.accent).line_height(LineHeight::Relative(line_height)).wrapping(Wrapping::None).font(body_bold()).into()
        };
        let upcoming = text(next).size(fsize).color(pal().text_secondary).line_height(LineHeight::Relative(line_height)).wrapping(Wrapping::None);
        let upcoming = if self.lyric_bold { upcoming.font(body_bold()) } else { upcoming };
        container(column![current, upcoming].spacing(gap))
            .width(Length::Fill)
            .height(Length::Fixed(size::LYRICS_SAMPLE_H))
            .padding(space::S)
            .align_y(Alignment::Center)
            .clip(true)
            .style(|_| container::Style {
                background: Some(Background::Color(pal().bg_base)),
                border: iced::Border { color: pal().border_line, width: stroke::HAIRLINE, radius: RADIUS.into() },
                ..Default::default()
            })
            .into()
    }

    pub(super) fn lyrics_options_view(&self, full: bool) -> Element<'_, Message> {
        use ui::theme::lyrics as ly;
        let sizes = ly::SIZE_NAMES.map(|n| i18n::tr(n).to_string()).to_vec();
        let steps = ly::STEP_NAMES.map(|n| i18n::tr(n).to_string()).to_vec();
        // The three lists are as wide as the longest choice of any, so their edges meet.
        let pick_w = pick_width(sizes.iter().chain(&steps), size::ZOOM_PICK_W);
        let rows = column![
            Self::fixed_row(self.popover_row(i18n::tr("Text size"), "", self.choice_list(sizes, self.lyric_size, pick_w, Message::SetLyricSize))),
            Self::fixed_row(self.popover_row(i18n::tr("Line spacing"), "", self.choice_list(steps.clone(), self.lyric_gap, pick_w, Message::SetLyricGap))),
            Self::fixed_row(self.popover_row(i18n::tr("Line height"), "", self.choice_list(steps, self.lyric_line_height, pick_w, Message::SetLyricLineHeight))),
            Self::fixed_row(self.popover_switch_row(i18n::tr("Bold"), self.lyric_bold, true, Message::ToggleLyricBold)),
            Self::fixed_row(self.popover_switch_row(i18n::tr("Karaoke"), self.lyric_karaoke, true, Message::ToggleLyricKaraoke)),
            Self::fixed_row(self.popover_switch_row(i18n::tr("Vizamba Karaoke"), self.karaoke_dsp, self.lyric_karaoke, Message::ToggleVizambaKaraoke)),
            container(text(self.vizamba_karaoke_status()).size(ty::CAPTION).color(pal().text_secondary).wrapping(iced::widget::text::Wrapping::Word)).width(Length::Fill).height(Length::Fixed(size::OPTIONS_NOTE_H)).padding([0.0, space::S]).align_y(Alignment::Center),
            Self::fixed_row(self.popover_switch_row(i18n::tr("Jumping to a line plays"), self.lyric_jump_plays, true, Message::ToggleLyricJumpPlays)),
        ]
        .spacing(space::XXS);
        let Some(anchor) = self.lyrics_options_anchor(full) else { return Space::new().into() };
        let changed = !self.lyric_options_default();
        let reset = Self::gate(
            text_button(i18n::tr("RESET"), self.accent, false)
                .on_press_maybe(changed.then_some(Message::ResetLyricOptions)),
            changed,
        );
        let header = container(row![label(i18n::tr("Lyrics")), Space::new().width(Length::Fill), tip(reset, i18n::tr("Back to the default look"))].align_y(Alignment::Center))
            .height(Length::Fixed(size::OPTIONS_HEADER_H))
            // The rows' inset, so the title and RESET stand on their edges.
            .padding([0.0, space::S])
            .align_y(Alignment::Center);
        // In a window shorter than the card the rows scroll (the header and the example stay).
        let card_h = size::LYRICS_OPTIONS_H.min(self.window.height - 2.0 * space::XS);
        let card = container(column![header, self.lyrics_sample(), themed_scroll(rows, self.accent).height(Length::Fill)].spacing(space::S))
            .width(Length::Fixed(size::LYRICS_OPTIONS_W))
            .height(Length::Fixed(card_h))
            .padding(space::M)
            .style(|_| card_style());
        self.popover(anchor, self.appear(card.into()), size::LYRICS_OPTIONS_W, card_h, Message::CloseLyricsOptions)
    }

    pub(super) fn vizamba_karaoke_status(&self) -> &'static str {
        if !self.lyric_karaoke {
            return i18n::tr("Switch Karaoke on to use it.");
        }
        if !self.karaoke_dsp {
            return i18n::tr("Listens to the song to time each word.");
        }
        let Some(id) = self.queue.current() else { return i18n::tr("Nothing is playing.") };
        match self.lyrics.get(&id) {
            Some(Some(l)) if !l.synced => i18n::tr("This song's lyrics have no times."),
            Some(Some(l)) if !Self::needs_alignment(l) => i18n::tr("This song's lyrics already have word times."),
            Some(Some(_)) if self.aligned.get(&id).is_some_and(|a| a.lines.iter().any(|o| !o.weak && !o.syllables.is_empty())) => i18n::tr("Following the singing in this song."),
            Some(Some(_)) if self.aligned.contains_key(&id) => i18n::tr("Could not follow the singing in this song."),
            Some(Some(_)) if self.track_failed.contains(&id) => i18n::tr("Could not listen to this song."),
            Some(Some(_)) if self.track_pending.contains(&id) || self.aligning.contains(&id) => i18n::tr("Listening to this song…"),
            Some(Some(_)) => i18n::tr("Getting ready to listen to this song…"),
            Some(None) => i18n::tr("This song has no lyrics."),
            None => i18n::tr("Waiting for the lyrics…"),
        }
    }

    pub(super) fn lyric_options_default(&self) -> bool {
        (self.lyric_size, self.lyric_gap, self.lyric_line_height, self.lyric_bold, self.lyric_jump_plays, self.lyric_karaoke, self.karaoke_dsp) == (1, 1, 1, false, true, true, true)
    }

    pub(super) fn karaoke_progress(&self, i: usize) -> Option<f32> {
        if !self.lyric_karaoke {
            return None;
        }
        let lyrics = self.lyrics.get(&self.queue.current()?)?.as_ref()?;
        if !lyrics.synced {
            return None;
        }
        let line = lyrics.lines.get(i)?;
        let next = lyrics.lines[i + 1..].iter().filter_map(|l| l.start_ms).find(|s| Some(*s) > line.start_ms);
        let id = self.queue.current()?;
        if self.karaoke_dsp && line.words.is_empty() {
            let from = self.aligned_from.get(&id).copied().unwrap_or(0);
            if let (Some(a), true) = (self.aligned.get(&id), line.start_ms.is_some_and(|s| s >= from)) {
                if let Some(out) = a.lines.get(i).filter(|o| !o.weak && !o.syllables.is_empty()) {
                    return Some(karaoke::aligned_progress(out, &line.text, (self.live_position() * 1000.0) as i64));
                }
            }
        }
        let from = self.vocals_from.get(&id).copied().unwrap_or(0);
        let vocals = if line.start_ms.is_some_and(|s| s >= from) { self.vocals.get(&id).map_or(&[][..], |v| v.as_slice()) } else { &[][..] };
        sung_progress(line, next, (self.live_position() * 1000.0) as i64, vocals)
    }

    pub(super) fn live_position(&self) -> f64 {
        let shown = self.shown_position();
        if self.player.is_some() && self.dragging.is_none() && !(self.paused || self.finished) {
            shown + self.last_tick.elapsed().as_secs_f64().min(0.25)
        } else {
            shown
        }
    }

    /// How wide a character is, in ems (the font size). Wide scripts are much wider than Latin.
    pub(super) fn char_em(c: char) -> f32 {
        match c as u32 {
            0x300..=0x36F => 0.0, // combining marks
            0x1100..=0x11FF | 0x2E80..=0xA4CF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 => 1.0, // CJK, kana, hangul, fullwidth
            0x1F000..=0x1FAFF => 1.2, // emoji
            0x370..=0x52F => 0.66,    // Greek, Cyrillic
            0x590..=0x6FF | 0xE00..=0xE7F => 0.62, // Hebrew, Arabic, Thai
            _ => 0.6,
        }
    }

    /// How many rows a lyric line takes once it wraps to `text_w`: the wrapping is played out
    /// word by word with the character widths above (every wide character may end a row), and
    /// leans toward too many rows, since a slot that is too tall only leaves some room while one
    /// that is too short makes lines overlap. The bold face (the current line) is wider, so its
    /// width is used for every line, and no line changes height when it becomes current.
    pub(super) fn lyric_rows(line: &str, size: f32, text_w: f32) -> usize {
        let max = (text_w / (size * 1.08)).max(1.0); // in ems, with the bold face's extra width
        let space = 0.3;
        let (mut rows, mut x) = (1usize, 0.0f32);
        let mut word = 0.0f32;
        let flush = |word: &mut f32, rows: &mut usize, x: &mut f32| {
            if *word <= 0.0 {
                return;
            }
            let lead = if *x > 0.0 { space } else { 0.0 };
            if *x + lead + *word > max {
                if *x > 0.0 {
                    *rows += 1;
                    *x = 0.0;
                }
                if *word > max {
                    // A word wider than a row breaks across rows.
                    *rows += (*word / max).ceil() as usize - 1;
                    *x = *word % max;
                } else {
                    *x = *word;
                }
            } else {
                *x += lead + *word;
            }
            *word = 0.0;
        };
        for c in line.chars() {
            let em = Self::char_em(c);
            if c.is_whitespace() {
                flush(&mut word, &mut rows, &mut x);
            } else if em >= 1.0 {
                flush(&mut word, &mut rows, &mut x);
                word = em; // each wide character is a place to break
                flush(&mut word, &mut rows, &mut x);
            } else {
                word += em;
            }
        }
        flush(&mut word, &mut rows, &mut x);
        rows
    }

    /// Height of a lyric line's slot: its rows, and the gap after it. The same estimate places
    /// every line, so no text has to be measured.
    pub(super) fn lyric_slot_h(line: &str, size: f32, text_w: f32, gap: f32, line_height: f32) -> f32 {
        Self::lyric_rows(line, size, text_w) as f32 * size * line_height + gap
    }

    /// The lyrics: every line wrapped to the width, the current one in accent. Left-aligned in
    /// the panel and centred in full screen. They follow the song until the reader scrolls
    /// (wheel); a click on a synced line jumps to its time.
    pub(super) fn lyrics_view(&self, area: f32, width: f32, full: bool) -> Element<'_, Message> {
        self.lyrics_view_in(area, width, full, false)
    }

    pub(super) fn lyrics_view_in(&self, area: f32, width: f32, full: bool, mini: bool) -> Element<'_, Message> {
        use iced::widget::text::{LineHeight, Wrapping};
        let area = area.max(0.0);
        let mut lines = self.lyric_lines();
        if lines.is_empty() {
            lines.push(String::new());
        }
        let (fsize, gap) = {
            let (small, large) = ui::theme::lyrics::SIZES[self.lyric_size];
            let (near, far) = ui::theme::lyrics::GAPS[self.lyric_gap];
            if full { (large, far) } else { (small, near) }
        };
        let line_height = ui::theme::lyrics::LINE_HEIGHTS[self.lyric_line_height];
        let pad = if full { space::XXL } else if mini { space::M } else { space::L };
        let widest = if full { size::LYRICS_FULL_W } else { f32::MAX };
        let text_w = (width - 2.0 * pad).min(widest).max(fsize * 4.0);

        let heights: Vec<f32> = lines.iter().map(|l| Self::lyric_slot_h(l, fsize, text_w, gap, line_height)).collect();
        let mut tops = Vec::with_capacity(lines.len());
        let mut acc = 0.0;
        for h in &heights {
            tops.push(acc);
            acc += h;
        }
        let max_top = (acc - area).max(0.0);
        // The viewport top: centred on the (gliding) current line, or wherever the reader left it.
        let centre = |i: usize| tops[i] + (heights[i] - gap) / 2.0;
        let p = self.lyric_p.clamp(0.0, (lines.len() - 1) as f32);
        let (i0, frac) = (p.floor() as usize, p - p.floor());
        let i1 = (i0 + 1).min(lines.len() - 1);
        let followed = centre(i0) + (centre(i1) - centre(i0)) * frac - area / 2.0;
        let top = if self.lyric_follow || mini {
            let to = followed.clamp(0.0, max_top);
            if mini || self.lyric_blend >= 1.0 {
                to
            } else {
                let from = self.lyric_scroll.clamp(0.0, max_top);
                from + (to - from) * ease_in_out(self.lyric_blend)
            }
        } else {
            self.lyric_scroll
        }
        .clamp(0.0, max_top);
        if !mini {
            self.lyric_seen.set((top, max_top));
        }

        let found = self.queue.current().and_then(|id| self.lyrics.get(&id)).and_then(|l| l.as_ref());
        // With none, what is shown is a note ("Looking for lyrics…"), which is not a line of the song.
        let (words_of_song, synced) = (found.is_some(), found.is_some_and(|l| l.synced));
        let note = self.lyric_note().map(|(_, note)| note);
        let presses = synced || note.is_some();
        let mix = |a: Color, b: Color, t: f32| Color {
            r: a.r + (b.r - a.r) * t,
            g: a.g + (b.g - a.g) * t,
            b: a.b + (b.b - a.b) * t,
            a: a.a + (b.a - a.a) * t,
        };
        let average_slot = acc / lines.len() as f32;
        let zone = (if full { size::LYRICS_FADE_LINES_FULL } else { size::LYRICS_FADE_LINES }) * average_slot;
        // Beside the cover the lines start at one edge.
        let centred = (full && !self.full_cover_shown()) || mini;
        let horizontal = if centred { iced::alignment::Horizontal::Center } else { iced::alignment::Horizontal::Left };
        let mut col = column![];
        let mut first_top = None;
        for (i, line) in lines.iter().enumerate() {
            if tops[i] + heights[i] < top || tops[i] > top + area {
                continue; // off screen: not built
            }
            first_top.get_or_insert(tops[i]);
            let focus = (1.0 - (i as f32 - self.lyric_p).abs()).clamp(0.0, 1.0);
            let focus = focus * focus * (3.0 - 2.0 * focus); // smoothstep: the line fades in as it arrives
            // A hovered (clickable) line lightens a little; the active line never changes.
            let hovered = presses && self.lyric_hover == Some(i) && focus < 0.01;
            let resting = if hovered { mix(pal().text_secondary, pal().text_primary, tint::LYRIC_HOVER) } else { pal().text_secondary };
            let colour = mix(resting, self.accent, focus);
            // Blur grows linearly from 0 at the inner edge of the edge zone to 1 at the view's edge.
            let middle = tops[i] + (heights[i] - gap) / 2.0 - top;
            // Lines fade out toward the top and bottom edge (0% at the inner edge of the zone, fully
            // transparent at the edge itself). The active line never fades.
            // Nothing fades where there is nothing to scroll to: a note, or a few short lines.
            let fade = if max_top > 0.0 { (1.0 - middle.min(area - middle) / zone).clamp(0.0, 1.0) * (1.0 - focus) } else { 0.0 };
            let shown = alpha(colour, colour.a * (1.0 - fade));
            let bold = self.lyric_bold || focus > 0.5;
            let sweep = (focus > 0.0).then(|| self.karaoke_progress(i)).flatten();
            let body: Element<'_, Message> = match sweep {
                Some(progress) => {
                    let ahead = mix(resting, pal().text_primary, focus);
                    let faded = |c: Color| alpha(c, c.a * (1.0 - fade));
                    let (full, blend) = sweep_weights(line.chars().count(), progress, ui::theme::lyrics::FEATHER_CHARS);
                    let offsets: Vec<usize> = line.char_indices().map(|(b, _)| b).collect();
                    let at = |k: usize| offsets.get(k).copied().unwrap_or(line.len());
                    let mut spans: Vec<iced::widget::text::Span<'_, ()>> = Vec::new();
                    spans.push(iced::widget::span(line[..at(full)].to_string()).color(shown));
                    for (k, w) in blend.iter().enumerate() {
                        spans.push(iced::widget::span(line[at(full + k)..at(full + k + 1)].to_string()).color(faded(mix(ahead, colour, *w))));
                    }
                    spans.push(iced::widget::span(line[at(full + blend.len())..].to_string()).color(faded(ahead)));
                    iced::widget::rich_text(spans)
                        .size(fsize)
                        .line_height(LineHeight::Relative(line_height))
                        .wrapping(Wrapping::WordOrGlyph)
                        .align_x(mirror::rich_side(line, horizontal, heights[i] - gap < 1.5 * fsize * line_height))
                        .font(if bold { body_bold() } else { body_font() })
                        .into()
                }
                None => {
                    let t = text(line.clone())
                        .size(fsize)
                        .color(shown)
                        .line_height(LineHeight::Relative(line_height))
                        .wrapping(Wrapping::WordOrGlyph)
                        .align_x(horizontal);
                    if bold { t.font(body_bold()) } else { t }.into()
                }
            };
            // Only the words themselves are clickable (the line's whole row is not).
            let words = container(body).max_width(text_w);
            let words: Element<'_, Message> = match note {
                Some(LyricNote::Retry) => tip(words, i18n::tr("Try again")),
                Some(LyricNote::Settings) => tip(words, i18n::tr("Open Settings")),
                None if words_of_song => tip(words, if synced { i18n::tr("Jump to this line") } else { i18n::tr("These lyrics have no times") }),
                None => words.into(),
            };
            let hit = mouse_area(words)
                .on_enter(Message::LyricHover(i, true))
                .on_exit(Message::LyricHover(i, false))
                .on_press(Message::LyricSeek(i))
                .interaction(if presses { mouse::Interaction::Pointer } else { mouse::Interaction::None });
            col = col.push(
                container(hit)
                    .width(Length::Fill)
                    .height(Length::Fixed(heights[i]))
                    .padding(Padding { left: pad, right: pad, ..Padding::ZERO })
                    .align_x(if centred { Alignment::Center } else { Alignment::Start }),
            );
        }
        let y = first_top.unwrap_or(0.0) - top + first_line_y(acc - gap, area, full && self.full_cover_shown());
        let view = clip::clip(container(pin(col).y(y).width(Length::Fill).height(Length::Fill)).width(Length::Fill).height(Length::Fixed(area)));
        if mini {
            return view.into();
        }
        mouse_area(view)
            .on_scroll(|d| {
                Message::LyricsWheel(match d {
                    mouse::ScrollDelta::Lines { y, .. } => y * size::WHEEL_STEP,
                    mouse::ScrollDelta::Pixels { y, .. } => y,
                })
            })
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::{first_line_y, note_offer, LyricNote};

    #[test]
    fn a_note_stands_beside_the_middle_of_the_cover() {
        assert_eq!(first_line_y(80.0, 800.0, true), 360.0);
        assert_eq!(first_line_y(80.0, 800.0, false), 0.0, "without a cover it stays where it was");
        assert_eq!(first_line_y(2000.0, 800.0, true), 0.0, "lines that fill the view start at its top");
    }

    #[test]
    fn a_lyrics_note_offers_a_retry_or_the_switch_only_where_that_helps() {
        let offer = |found, looking, failed, local, lrclib, taken| note_offer(found, looking, failed, local, lrclib, taken);
        assert_eq!(offer(Some(false), false, true, false, true, false), Some(LyricNote::Retry));
        assert_eq!(offer(Some(false), true, false, false, true, false), None, "already looking");
        assert_eq!(offer(Some(false), false, false, false, false, false), Some(LyricNote::Settings));
        assert_eq!(offer(None, false, false, true, false, false), Some(LyricNote::Settings), "a local file");
        assert_eq!(offer(None, false, false, false, false, false), None, "still loading from the server");
        assert_eq!(offer(Some(false), false, false, false, false, true), None, "taken off by hand");
        assert_eq!(offer(Some(false), false, false, false, true, false), None, "nothing more to do");
        assert_eq!(offer(Some(true), false, false, false, false, false), None);
    }
}
