//! The player bar and its controls.

use iced::widget::column;

use super::*;

impl App {
    /// Progress line that turns into loudness bars while hovered; click or drag to seek.
    pub(super) fn scrubber(&self, shown: f64, total: f64, h: f32, bars_ok: bool, at_bottom: bool) -> Element<'_, Message> {
        let accent = self.accent;
        // Eased 0..1; with the bars switched off (narrow bar) the scrubber stays a thin line.
        let t = if bars_ok && self.queue.current().is_some() { let t = self.hover_t; t * t * (3.0 - 2.0 * t) } else { 0.0 };
        let wave = !at_bottom && seekwave::fits(h) && self.queue.current().is_some() && !self.radio_live();
        let (raised, t) = if wave { seekwave::hover(t) } else { (0.0, t) };
        let ppx = (self.screen_scale * self.scale()).max(0.1);
        let frac = (shown / total.max(1.0)).clamp(0.0, 1.0) as f32;
        // The line moves by itself only while the song does, with Animations on, and not while it is held.
        let moves = self.animations && self.button_shows_pause() && self.queue.current().is_some() && !self.radio_live();
        let rate = if moves && total > 0.0 && self.dragging.is_none() { (1.0 / total) as f32 } else { 0.0 };
        let rolling = wave && moves;
        let levels: Vec<f32> = if self.player.is_some() {
            self.levels.get(&self.queue.current().unwrap_or(0)).cloned().unwrap_or_default()
        } else {
            Vec::new()
        };
        container(responsive(move |size| {
            let w = size.width.max(1.0);
            let body: Element<'_, Message> = if t > 0.0 {
                let count = ((w / 4.0) as usize).max(1);
                let gap = t; // bars start fused into one line and part as they grow
                let bw = ((w - (count - 1) as f32 * gap) / count as f32).max(0.5);
                let mut bars = row![].spacing(gap);
                for k in 0..count {
                    let lo = k * levels.len() / count;
                    let hi = ((k + 1) * levels.len() / count).max(lo + 1).min(levels.len());
                    let level = levels.get(lo..hi).map_or(0.15, |s| s.iter().cloned().fold(0.0, f32::max));
                    let full = (h * (0.1 + 0.9 * level.sqrt())).clamp(2.0, h);
                    // Each bar grows slightly after its left neighbour: a quick wave.
                    let tk = (t * 1.6 - 0.6 * k as f32 / count as f32).clamp(0.0, 1.0);
                    let tk = tk * tk * (3.0 - 2.0 * tk);
                    let bh = stroke::SEEK_BAR + (full - stroke::SEEK_BAR) * tk;
                    let colour = if (k as f32 + 0.5) / count as f32 <= frac { accent } else { pal().track };
                    bars = bars.push(
                        container(container(Space::new()).width(Length::Fixed(bw)).height(Length::Fixed(bh)).style(move |_| {
                            container::Style { background: Some(Background::Color(colour)), ..Default::default() }
                        }))
                        .height(Length::Fixed(h))
                        .align_y(Alignment::Center),
                    );
                }
                bars.into()
            } else {
                seekwave::SeekWave { frac, rate, rolling, raised, low: at_bottom, accent, track: pal().track, ppx, height: h }.into()
            };
            // Nothing is loaded: there is nothing to seek in.
            if self.queue.current().is_none() {
                return body;
            }
            // A station has no length to move in: the line is only drawn.
            if self.radio_live() {
                return tip(body, i18n::tr("Live: a station cannot be sought"));
            }
            // A party member watches the line move; only the DJ takes hold of it.
            if self.follows_dj() {
                return mouse_area(tip(body, i18n::tr("The DJ controls the music"))).interaction(mouse::Interaction::NotAllowed).into();
            }
            mouse_area(tip(body, i18n::tr("Seek: click or drag")))
                .on_enter(Message::ScrubHover(true))
                .on_exit(Message::ScrubHover(false))
                .on_move(move |p| Message::ScrubMove((p.x / w).clamp(0.0, 1.0)))
                .on_press(Message::ScrubPress)
                .on_release(Message::SeekRelease)
                .interaction(mouse::Interaction::Pointer)
                .into()
        })
        .width(Length::Fill)
        .height(Length::Fixed(h)))
        .clip(true)
        .into()
    }

    /// The volume control: the mute / boost icon, the slider and its percentage.
    pub(super) fn volume_control(&self, full: bool) -> Element<'_, Message> {
        let (glyph, glyph_colour, volume_tip) = if self.muted {
            (ph::SPEAKER_X, pal().text_muted, i18n::tr("Muted. Click to unmute"))
        } else if self.boost {
            (ph::LIGHTNING, self.accent, i18n::tr("Boost on (+3.5 dB). Click to mute, hold to turn the boost off"))
        } else {
            (ph::SPEAKER_HIGH, pal().text_secondary, i18n::tr("Volume on. Click to mute, hold to boost"))
        };
        // The wheel over the volume control turns it up (away from you) or down.
        let wheel = |d: mouse::ScrollDelta| {
            Message::VolumeWheel(match d {
                mouse::ScrollDelta::Lines { y, .. } => y * VOLUME_WHEEL_STEP,
                mouse::ScrollDelta::Pixels { y, .. } => y * VOLUME_WHEEL_STEP / VOLUME_WHEEL_PIXELS,
            })
        };
        // The tooltip of the icon says the level too (the percentage beside the slider is not there when it is only the icon).
        let level = format!("{}%  ·  {}  ·  {}", (self.volume * 100.0).round() as u32, volume_tip, i18n::tr("Scroll to change the volume"));
        let wash = if self.vol_press.is_some() { Some(tint::SOFT_PRESSED) } else { self.volume_icon_hover.then_some(tint::HOVER) };
        let accent = self.accent;
        let face = container(icon(glyph, icon_size::M).color(if self.volume_icon_hover { pal().text_primary } else { self.icon_on_bar(glyph_colour) }))
            .center(Length::Fixed(size::TARGET))
            .style(move |_| container::Style { background: wash.map(|a| Background::Color(alpha(accent, a))), border: iced::Border { radius: pal().soft.into(), ..Default::default() }, ..Default::default() });
        let icon_el = tip(
            // A button would only fire on release; the hold needs the press itself.
            mouse_area(face)
                .on_press(Message::VolumeIconDown)
                .on_enter(Message::VolumeIconHover(true))
                .on_exit(Message::VolumeIconHover(false))
                .interaction(mouse::Interaction::Pointer),
            &level,
        );
        if !full {
            return mouse_area(icon_el).on_scroll(wheel).into();
        }
        // The percentage sits right after the bar and always takes its room, so showing it moves nothing. A click on it turns it
        // into a field for an exact value.
        let shown = self.volume_hover || self.volume_dragging || self.volume_icon_hover;
        let percent: Element<'_, Message> = match &self.volume_edit {
            Some(typed) => self.field(
                Field::Volume,
                text_input("", typed)
                    .on_input(Message::VolumeEditInput)
                    .on_submit(Message::VolumeEditDone)
                    .padding([space::XS, space::XXS])
                    .size(ty::CAPTION)
                    .line_height(iced::widget::text::LineHeight::Absolute(size::VOLUME_FIELD_LINE.into()))
                    .align_x(Alignment::Center)
                    .style(input_style(self.accent))
                    .width(Length::Fixed(size::VOLUME_PCT_W)),
            ),
            None => tip(
                // In the middle of its box, so the number sits evenly in the wash under the pointer and in the field.
                button(container(text(format!("{}%", (self.volume * 100.0).round() as u32)).size(ty::CAPTION).wrapping(iced::widget::text::Wrapping::None)).center(Length::Fill))
                    .padding(0.0)
                    .width(Length::Fixed(size::VOLUME_PCT_W))
                    .height(Length::Fixed(size::TARGET))
                    .style(ghost_button(if shown { self.on_bar(pal().text_secondary) } else { Color::TRANSPARENT }, pal().text_primary))
                    .tactile()
                    .on_press(Message::VolumeEdit),
                i18n::tr("Click to type the volume"),
            ),
        };
        // The bar, the gap and the percentage are one place for the pointer, so the percentage does not flicker between them.
        let bar = mouse_area(
            row![
                slider(0.0..=1.0, self.volume, Message::VolumeDrag)
                    .on_release(Message::VolumeDone)
                    .step(0.01_f32)
                    .style(slider_style(self.accent))
                    .width(Length::Fixed(size::VOLUME_W))
                    .height(size::TARGET),
                percent,
            ]
            .spacing(space::XS)
            .align_y(Alignment::Center),
        )
        .on_enter(Message::VolumeHover(true))
        .on_exit(Message::VolumeHover(false));
        let volume = row![icon_el, bar].spacing(space::S).align_y(Alignment::Center);
        mouse_area(volume).on_scroll(wheel).into()
    }

    pub(super) fn lyrics_button(&self) -> Element<'_, Message> {
        tip(
            icon_button(ph::QUOTES, icon_size::M)
                .style(self.bar_look(ghost_button(if self.lyrics_open() { self.accent } else { pal().text_secondary }, pal().text_primary)))
                .on_press(Message::ToggleLyrics),
            i18n::tr("Lyrics"),
        )
    }

    pub(super) fn full_screen_button(&self) -> Element<'_, Message> {
        tip(
            icon_button(if self.lyrics_full { ph::ARROWS_IN } else { ph::ARROWS_OUT }, icon_size::M)
                .style(self.bar_look(ghost_button(if self.lyrics_full { self.accent } else { pal().text_secondary }, pal().text_primary)))
                .on_press(Message::ToggleLyricsFull),
            match (self.lyrics_full, self.full_viz) {
                (true, _) => i18n::tr("Leave full screen"),
                (false, true) => i18n::tr("Full screen visualizer"),
                (false, false) => i18n::tr("Full screen lyrics"),
            },
        )
    }

    /// The star of the song that plays: the same button the song's name has under it in a tall bar.
    pub(super) fn favourite_button(&self) -> Element<'_, Message> {
        let (starred, words, press) = self.playing_star();
        tip(icon_button_of(Self::turning_icon(ph::STAR, icon_size::S)).style(self.bar_look(mark_button(self.accent, starred))).on_press_maybe(press), words)
    }

    /// Is the song that plays a favourite, what a press on its star does in words, and that press where it can be done.
    pub(super) fn playing_star(&self) -> (bool, &'static str, Option<Message>) {
        let song = self.queue.current().and_then(|id| self.queue.meta(id)).and_then(|m| m.id.as_deref());
        let starred = song.is_some_and(|id| self.favourites.contains(id));
        let press = song.is_none_or(|id| can_star(id, self.server.is_some())).then_some(Message::ToggleFavourite);
        (starred, if starred { i18n::tr("Remove from favourites") } else { i18n::tr("Add to favourites") }, press)
    }

    pub(super) fn repeat_button(&self, pad: [f32; 2]) -> Element<'_, Message> {
        let label = match self.queue.repeat {
            Repeat::Off => i18n::tr("Repeat: off. Click to repeat all"),
            Repeat::All => i18n::tr("Repeat: all. Click to repeat one song"),
            Repeat::One => i18n::tr("Repeat: one song. Click to turn repeat off"),
        };
        let drives = !self.follows_dj();
        tip(
            Self::gate(
                button(Self::turning_icon(if self.queue.repeat == Repeat::One { ph::REPEAT_ONCE } else { ph::REPEAT }, icon_size::M))
                    .padding(pad)
                    .style(self.bar_look(soft_button(self.accent, drives && self.queue.repeat != Repeat::Off, 1.0))).tactile()
                    .on_press_maybe(drives.then_some(Message::CycleRepeat)),
                drives,
            ),
            self.player_words(label),
        )
    }

    pub(super) fn shuffle_button(&self, pad: [f32; 2]) -> Element<'_, Message> {
        let on = self.queue.shuffle();
        let drives = !self.follows_dj();
        tip(
            Self::gate(button(Self::turning_icon(ph::SHUFFLE, icon_size::M)).padding(pad).style(self.bar_look(soft_button(self.accent, drives && on, 1.0))).tactile().on_press_maybe(drives.then_some(Message::ToggleShuffle)), drives),
            self.player_words(if on { i18n::tr("Shuffle: on") } else { i18n::tr("Shuffle: off") }),
        )
    }

    pub(super) fn bar_more_view(&self, at: Point) -> Element<'_, Message> {
        use barplan as barbit;
        let hidden = self.bar_hidden.get();
        if hidden == 0 {
            return Space::new().into();
        }
        // Every button of the menu is one 32 px target, so the card's size is exact.
        let pad = [(size::TARGET - icon_size::M) / 2.0; 2];
        let mut buttons = row![].spacing(space::XS).align_y(Alignment::Center);
        let mut n = 0.0;
        for (bit, element) in [
            (barbit::SHUFFLE, container(self.shuffle_button(pad)).width(Length::Fixed(size::TARGET)).center_x(Length::Fixed(size::TARGET)).into()),
            (barbit::REPEAT, container(self.repeat_button(pad)).width(Length::Fixed(size::TARGET)).center_x(Length::Fixed(size::TARGET)).into()),
            (barbit::DEVICES, self.devices_button()),
            (barbit::RADIO, self.radio_button()),
            (barbit::LYRICS, self.lyrics_button()),
            (barbit::MINI, self.mini_lyrics_button()),
            (barbit::FULL, self.full_screen_button()),
        ] {
            if hidden & bit != 0 {
                buttons = buttons.push(element);
                n += 1.0;
            }
        }
        let mut body = column![].spacing(space::XS).align_x(Alignment::Start);
        let mut width = n * size::TARGET + (n - 1.0).max(0.0) * space::XS;
        let mut height = 0.0;
        if n > 0.0 {
            body = body.push(buttons);
            height += size::TARGET;
        }
        if hidden & barbit::VOLUME != 0 {
            let w = size::TARGET + space::S + size::VOLUME_W + space::XS + size::VOLUME_PCT_W;
            width = width.max(w);
            if height > 0.0 {
                height += space::XS;
            }
            body = body.push(self.volume_control(true));
            height += size::TARGET;
        }
        let card_w = width + 2.0 * space::S;
        let card_h = height + 2.0 * space::S;
        let card = self.appear_sized(container(body).padding(space::S).width(Length::Fixed(card_w)).style(|_| card_style()).into(), Length::Fixed(card_w), Length::Fixed(card_h));
        // The whole card takes the clicks, also in the gaps between its buttons.
        let card: Element<'_, Message> = mouse_area(card).on_press(Message::Noop).on_right_press(Message::Noop).interaction(mouse::Interaction::Idle).into();
        // Right under the three dots, wherever the bar puts them (the menu is laid out in the window's
        // own frame, which a mirrored window flips back).
        let seen = self.bar_dots.get();
        let anchor = if seen.width > 0.0 {
            let x = if i18n::is_rtl() { self.window.width - seen.x - seen.width } else { seen.x };
            // (Drawn bounds count from the top of the window; the menu from below its title bar.)
            Rectangle::new(Point::new(x, seen.y - self.chrome()), seen.size())
        } else {
            Rectangle::new(Point::new(at.x - size::TARGET / 2.0, at.y - size::TARGET / 2.0), Size::new(size::TARGET, size::TARGET))
        };
        self.popover(anchor, card, card_w, card_h, Message::CloseBarMore)
    }

    /// The time at the right end of the progress line: the song's length, or what is left of it
    /// (counting down) when the user chose that. Pointing at it lights it up: it is a button.
    pub(super) fn end_time(&self, shown: f64, total: f64, width: Length, height: f32) -> Element<'_, Message> {
        if self.radio_live() {
            return container(text(i18n::tr("LIVE")).size(ty::CAPTION).color(self.on_bar(pal().text_secondary))).width(width).height(Length::Fixed(height)).align_x(Alignment::Center).align_y(Alignment::Center).into();
        }
        // A box that hugs the number keeps the same room on both sides of it; a fixed slot centres it.
        let pad = if width == Length::Shrink { space::XXS } else { 0.0 };
        let counting = self.show_remaining && total > 0.0;
        let words = if counting { format!("-{}", fmt((total - shown).max(0.0))) } else { fmt(total) };
        tip(
            button(container(text(words).size(ty::CAPTION)).width(width).height(Length::Fill).align_x(Alignment::Center).align_y(Alignment::Center))
                .padding([0.0, pad])
                .height(Length::Fixed(height))
                .style(bare_button(self.on_bar(pal().text_secondary), pal().text_primary))
                .tactile()
                .on_press(Message::ToggleRemaining),
            if self.show_remaining { i18n::tr("Showing the time left. Click to show the length") } else { i18n::tr("Showing the length. Click to show the time left") },
        )
    }

    /// Only the time left of the pause between songs, with the words in a tooltip, in a time label's place.
    pub(super) fn wait_tag(&self, left: u32, width: f32, side: Alignment) -> Element<'_, Message> {
        let (time, whole) = self.wait_words(left, 0.0, ty::CAPTION);
        let line = text(time).size(ty::CAPTION).color(self.on_bar(if self.paused { pal().text_secondary } else { self.accent }));
        container(tip(line, &whole)).width(Length::Fixed(width)).align_x(side).into()
    }

    /// The combined time of a compact bar: `1:23 / 4:01`, or `1:23 / -2:38` when it counts down.
    /// A click on it switches the second value between the length and the time left.
    pub(super) fn time_label(&self, shown: f64, total: f64, named: bool) -> Element<'_, Message> {
        // A bar too narrow for the song's name still says that it is between two songs, here.
        if let (false, Some(left)) = (named, self.waiting) {
            return self.wait_tag(left, size::BAR_TIME_W, Alignment::End);
        }
        // As wide as the plan budgets for it (`BAR_TIME_W`), so the rest of the bar never moves.
        if self.radio_live() {
            return container(text(i18n::tr("LIVE")).size(ty::CAPTION).color(self.on_bar(pal().text_secondary))).width(Length::Fixed(size::BAR_TIME_W)).align_x(Alignment::End).into();
        }
        container(
            // The two times keep their order in a mirrored window too.
            mirror::unmirrored(row![text(format!("{} /", fmt(shown))).size(ty::CAPTION).color(self.on_bar(pal().text_secondary)).wrapping(iced::widget::text::Wrapping::None), self.end_time(shown, total, Length::Shrink, size::TARGET)]
                .align_y(Alignment::Center)
                .into()),
        )
        .width(Length::Fixed(size::BAR_TIME_W))
        .align_x(Alignment::End)
        .into()
    }

    /// Cover, title, transport, progress and volume, adapted to the room they have.
    /// Priorities, most important first: play/pause, the progress scrubber,
    /// title, prev/next, cover, volume.
    pub(super) fn controls(&self, avail: f32, bar_w: f32, height: Length) -> Element<'_, Message> {
        let (title, artist) = self.queue_entry(self.playing_row());
        let total = if self.player.is_some() { self.duration } else { 0.0 };
        let shown = self.shown_position();

        // Compact (short, or narrow): the song, the buttons and the combined time on one row, the
        // progress line along the bottom edge, edge to edge.
        let compact = avail < size::BAR_COMPACT_H || bar_w < size::BAR_ROOMY_MIN_W;
        // The song's own buttons sit beside its name unless the bar is tall and wide enough for them under it.
        let inline = compact || avail < size::BAR_ACTIONS_MIN_H;
        let current_song = self.queue.current().and_then(|id| self.queue.meta(id)).and_then(|m| m.id.clone());
        let tight = bar_w < size::BAR_TIGHT_W; // buttons squeeze together but never disappear
        // Star, add to playlist and, while someone can be suggested to, suggest: the song's own buttons, kept together.
        let suggest_song = current_song.as_ref().filter(|_| !inline || bar_w >= size::BAR_SUGGEST_MIN_W).and_then(|_| self.bar_suggest_song());
        let song_buttons_w = barplan::song_buttons_width(2 + suggest_song.is_some() as usize, size::TARGET, space::XS);
        let cover_px = (avail - 2.0 * space::M).max(0.0);
        // The buttons keep `space.xs` between them even in a tight bar: they shrink instead.
        let (pad, gap) = if tight { (space::XS, space::XS) } else { (space::S, space::XS) };
        // What fits: the controls that do not move, one at a time and in one order, into the overflow menu.
        let widths = barplan::Widths {
            padding: if compact { 2.0 * space::M } else { 2.0 * space::L },
            gap,
            block: if compact { space::M } else { space::L },
            slot: icon_size::M + 2.0 * pad,
            play: icon_size::L + 2.0 * space::S,
            seek_min: size::BAR_SEEK_MIN_W,
            info: size::BAR_INFO_W,
            info_wide: size::BAR_INFO_W_WIDE,
            info_extra: size::BAR_INFO_COMPACT_EXTRA,
            cover: size::BAR_COVER_INFO_W.max(cover_px + space::M + size::BAR_COVER_TEXT_MIN_W),
            button: size::TARGET,
            volume: size::TARGET + space::S + size::VOLUME_W + space::XS + size::VOLUME_PCT_W,
            between: space::S,
            song_buttons: if inline && current_song.is_some() { song_buttons_w } else { 0.0 },
            time: size::BAR_TIME_W,
        };
        let plan = barplan::plan(bar_w, compact, !compact && bar_w >= size::BAR_COVER_MIN_W, &widths, (if self.dock_hides(Item::Lyrics) { barplan::LYRICS } else { 0 }) | if self.devices_button_wanted() { 0 } else { barplan::DEVICES } | if self.radio_of_playing().is_some() && self.can_radio() { 0 } else { barplan::RADIO });
        self.bar_hidden.set(plan.hidden());
        let show_cover = plan.cover;
        let show_volume = plan.shown & barplan::VOLUME != 0;
        let show_info = plan.info;
        let show_left = show_info || widths.song_buttons > 0.0;

        // The song and artist names lead to the album and to the artist's albums.
        let album_to = self.current_album_link();
        let info_room = (plan.side - if show_cover { cover_px + space::M } else { 0.0 } - if inline { song_buttons_w } else { 0.0 }).max(space::XXL);
        // During the pause between songs the countdown on one line may take more of it than the artist's name would.
        let artist_share = if self.waiting.is_some() { 0.65 } else { 0.4 };
        let (title_room, artist_room) = if inline { (info_room * (1.0 - artist_share), info_room * artist_share - space::XS) } else { (info_room, info_room) };
        let title_el = self.maybe_link(fit(&title, title_room, ty::BODY), ty::BODY, true, self.title_on_bar(), album_to);
        let artist_el = self.current_artist_el(fit(&artist, artist_room.max(space::XXL), ty::CAPTION), ty::CAPTION, artist_room.max(space::XXL));
        // Long names are cut off at the block's edge, so they never run into the transport.
        let info: Element<'_, Message> = if inline {
            // One line, so it fits beside the controls in a short bar.
            clip::clip(row![title_el, artist_el].spacing(space::XS).align_y(Alignment::Center)).into()
        } else {
            clip::clip(column![title_el, artist_el].spacing(space::XXS)).into()
        };
        let info = self.arriving_names(info);
        let has_current = self.queue.current().is_some_and(|id| self.queue.meta(id).is_some());
        let info: Element<'_, Message> = if has_current && !inline {
            // The star, playlist and info buttons need the room; a short bar shows just the name.
            // Each is a 32 px target with `space.xs` between them. A local file only has info.
            let mut actions = row![].spacing(space::XS);
            if let Some(song) = &current_song {
                actions = actions
                    .push(self.favourite_button())
                    .push(self.bar_action(ph::LIST_PLUS, false, i18n::tr("Add to playlist"), Some(Message::OpenAddToPlaylist(song.clone(), self.queue_entry(self.playing_row()).0))));
                if let Some(song) = &suggest_song {
                    actions = actions.push(self.suggest_button(song));
                }
            }
            actions = actions.push(self.bar_action(ph::INFO, false, i18n::tr("Song info"), Some(Message::OpenSongInfo)));
            column![info, actions].spacing(space::XS).into()
        } else {
            info
        };
        // A right click on the song opens its menu: the way to the info on a short bar.
        let info: Element<'_, Message> = if has_current { mouse_area(info).on_right_press(Message::SongMenu(SongRef::Current)).into() } else { info };
        // In full screen the cover's name box has the song; the block keeps its room, so the transport stays in the middle.
        let left: Element<'_, Message> = if self.full_cover_shown() {
            Space::new().width(Length::Fixed(plan.side)).into()
        } else if show_cover {
            // (In a short bar the song's buttons sit between the cover and the name, so they are never missing.)
            let mut r = row![self.bar_cover_source(cover_px), Space::new().width(Length::Fixed(space::M))].align_y(Alignment::Center);
            if let (true, Some(song)) = (inline, &current_song) {
                r = r
                    .push(self.favourite_button())
                    .push(Space::new().width(Length::Fixed(space::XS)))
                    .push(self.bar_action(ph::LIST_PLUS, false, i18n::tr("Add to playlist"), Some(Message::OpenAddToPlaylist(song.clone(), self.queue_entry(self.playing_row()).0))))
                    .push(Space::new().width(Length::Fixed(space::XS)));
                if let Some(song) = &suggest_song {
                    r = r.push(self.suggest_button(song)).push(Space::new().width(Length::Fixed(space::XS)));
                }
            }
            clip::clip(container(r.push(info)).width(Length::Fixed(plan.side))).into()
        } else if inline {
            // Beside the name, in one row: the star and add to playlist (they are about the song and never leave).
            let mut r = row![].spacing(space::XS).align_y(Alignment::Center);
            if let Some(song) = &current_song {
                r = r
                    .push(self.favourite_button())
                    .push(self.bar_action(ph::LIST_PLUS, false, i18n::tr("Add to playlist"), Some(Message::OpenAddToPlaylist(song.clone(), self.queue_entry(self.playing_row()).0))));
                if let Some(song) = &suggest_song {
                    r = r.push(self.suggest_button(song));
                }
            }
            if show_info {
                r = r.push(info);
            }
            clip::clip(container(r).width(Length::Fixed(plan.side))).into()
        } else {
            row![info].align_y(Alignment::Center).width(Length::Fixed(plan.side)).into()
        };

        let playing = self.button_shows_pause();
        let sp = || Space::new().width(Length::Fixed(gap));
        // A control that is on but sits in the overflow menu still shows it: the dots take the accent.
        let hidden = plan.hidden();
        let hidden_on = (hidden & barplan::SHUFFLE != 0 && self.queue.shuffle())
            || (hidden & barplan::REPEAT != 0 && self.queue.repeat != Repeat::Off)
            || (hidden & barplan::LYRICS != 0 && self.lyrics_open())
            || (hidden & barplan::MINI != 0 && self.mini_window.is_some())
            || (hidden & barplan::FULL != 0 && self.lyrics_full)
            || (hidden & barplan::DEVICES != 0 && self.devices.menu.as_ref().is_some_and(devices_view::Menu::is_from_bar))
            || (hidden & barplan::VOLUME != 0 && (self.muted || self.boost));
        let soft = |glyph: char, on: bool| button(icon(glyph, icon_size::M)).padding([space::XS, pad]).style(self.bar_look(soft_button(self.accent, on, 1.0))).tactile();
        // The play button is at the exact middle: previous (and repeat) to its left and next (and
        // shuffle, and the overflow button) to its right, in two halves of the same width.
        let mut before = row![].spacing(0.0).align_y(Alignment::Center);
        if plan.shown & barplan::REPEAT != 0 {
            before = before.push(self.repeat_button([space::XS, pad])).push(sp());
        }
        let drives = !self.follows_dj();
        let previous = if drives { self.keyed(i18n::tr("Previous"), Action::PreviousSong) } else { self.player_words(i18n::tr("Previous")).to_string() };
        before = before.push(tip(Self::gate(soft(ph::SKIP_BACK, false).on_press_maybe(drives.then_some(Message::Previous)), drives), &previous));
        // Play stays for a member whose player was stopped from outside: it joins the DJ again.
        let may_play = self.may_play();
        let play = tip(
            Self::gate(
                button(Self::turning_icon(if playing { ph::PAUSE } else { ph::PLAY }, icon_size::L))
                    .padding([space::XXS, space::S])
                    .style(self.bar_look(ghost_button(self.accent, pal().text_primary))).tactile()
                    .on_press_maybe(may_play.then_some(Message::TogglePause)),
                may_play,
            ),
            &if may_play { self.keyed(if playing { i18n::tr("Pause") } else { i18n::tr("Play") }, Action::PlayPauseHold) } else { i18n::tr("The DJ controls the music").to_string() },
        );
        // Next is always there; with no song after the current one it is disabled.
        let has_next = drives && self.bar_has_next();
        let mut after = row![].spacing(0.0).align_y(Alignment::Center);
        after = after.push(tip(
            Self::gate(button(icon(ph::SKIP_FORWARD, icon_size::M)).padding([space::XS, pad]).style(self.bar_look(soft_button(self.accent, false, 1.0))).tactile().on_press_maybe(has_next.then_some(Message::Next)), has_next),
            &if has_next { self.keyed(i18n::tr("Next"), Action::NextSong) } else { self.player_words(i18n::tr("There is no next song")).to_string() },
        ));
        if plan.shown & barplan::SHUFFLE != 0 {
            after = after.push(sp()).push(self.shuffle_button([space::XS, pad]));
        }
        // What does not fit moves in here, where the hidden controls open as a small menu.
        if plan.overflow {
            after = after.push(sp()).push(probe::probe(tip(soft(ph::DOTS_THREE, self.bar_more.is_some() || hidden_on).on_press(Message::ToggleBarMore), i18n::tr("More controls")), &self.bar_dots));
        }
        let transport = row![
            container(before).width(Length::FillPortion(1)).align_x(Alignment::End),
            sp(),
            play,
            sp(),
            container(after).width(Length::FillPortion(1)).align_x(Alignment::Start),
        ]
        .width(Length::Fill)
        .align_y(Alignment::Center);

        let mut right = row![].spacing(space::S).align_y(Alignment::Center);
        if plan.shown & barplan::DEVICES != 0 {
            right = right.push(self.devices_button());
        }
        if plan.shown & barplan::RADIO != 0 {
            right = right.push(self.radio_button());
        }
        if plan.shown & barplan::LYRICS != 0 {
            right = right.push(self.lyrics_button());
        }
        if show_volume {
            right = right.push(self.volume_control(plan.shown & barplan::SLIDER != 0));
        }
        if plan.shown & barplan::MINI != 0 {
            // The small lyrics window opens from here, just left of the full screen button.
            right = right.push(self.mini_lyrics_button());
        }
        if plan.shown & barplan::FULL != 0 {
            right = right.push(self.full_screen_button());
        }

        if compact {
            // Top: the song with its buttons | the transport | the combined time and the right-hand controls.
            // Bottom: the progress line, edge to edge on the very bottom of the bar (no side padding, nothing below it).
            let mut top = row![].spacing(space::M).align_y(Alignment::Center).padding([0.0, space::M]);
            if show_left {
                top = top.push(left);
            } else if plan.side > 0.0 {
                top = top.push(Space::new().width(Length::Fixed(plan.side)));
            }
            top = top.push(mirror::unmirrored(transport.into()));
            let mut end = row![Space::new().width(Length::Fill)].spacing(space::S).align_y(Alignment::Center);
            if plan.time {
                end = end.push(self.time_label(shown, total, show_info));
            }
            top = top.push(end.push(right).width(Length::Fixed(plan.side)));
            return column![container(top).height(Length::Fill).align_y(Alignment::Center), mirror::unmirrored(self.scrubber(shown, total, space::M, false, true))]
                .height(height)
                .into();
        }

        // A tall bar too narrow for the song's name counts the pause between songs down where the song's length is.
        let seek_end = match (show_info, self.waiting) {
            (false, Some(left)) => self.wait_tag(left, size::SEEK_TIME_W, Alignment::Center),
            _ => self.end_time(shown, total, Length::Fixed(size::SEEK_TIME_W), size::TARGET),
        };
        let seek = row![
            text(if self.radio_live() { String::new() } else { fmt(shown) }).size(ty::CAPTION).color(self.on_bar(pal().text_secondary)).width(Length::Fixed(size::SEEK_TIME_W)).align_x(Alignment::Center),
            self.scrubber(shown, total, size::SEEK_BARS_H, bar_w >= size::BAR_ROOMY_MIN_W, false),
            seek_end,
        ]
        .spacing(space::S)
        .align_y(Alignment::Center);
        let seek = container(seek).width(Length::Fill).max_width(size::SEEK_MAX_W);
        // The playback buttons and the progress line keep their usual order in every language.
        let (transport, seek) = (mirror::unmirrored(transport.into()), mirror::unmirrored(seek.into()));
        // In a short bar the progress line sits on the bottom edge and the buttons take the room above it.
        let short = avail < size::BAR_ACTIONS_MIN_H;
        let center = if short {
            column![container(transport).height(Length::Fill).align_y(Alignment::Center), container(seek).padding(Padding { bottom: space::XS, ..Padding::ZERO })]
                .align_x(Alignment::Center)
                .width(Length::Fill)
                .height(Length::Fill)
        } else {
            column![transport, seek].spacing(space::XXS).align_x(Alignment::Center).width(Length::Fill)
        };

        let mut line = row![].spacing(space::L).align_y(Alignment::Center).height(if short { Length::Fill } else { Length::Shrink });
        if show_left {
            line = line.push(left);
        } else if plan.side > 0.0 {
            line = line.push(Space::new().width(Length::Fixed(plan.side)));
        }
        line = line.push(center);
        if plan.side > 0.0 {
            line = line.push(row![Space::new().width(Length::Fill), right].width(Length::Fixed(plan.side)).align_y(Alignment::Center));
        }
        container(line).padding([0.0, space::L]).height(height).width(Length::Fill).align_y(Alignment::Center).into()
    }
}
