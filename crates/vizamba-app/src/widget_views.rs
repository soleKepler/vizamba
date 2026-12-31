//! Song rows, the equalizer and the visualizer.

use iced::widget::column;

use super::*;

/// The two looks of a strip of tabs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum TabLook {
    /// Small capitals (the theme studio).
    Studio,
    /// Big sections across the page (a profile).
    Sections,
}

/// How a tab's icon and words stand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum TabForm {
    Beside,
    Stacked,
    /// Stacked, one size smaller: the last way to keep the words.
    Small,
    Icons,
}

/// What fits a tab `each` wide, from the widest label as drawn beside the icon (`beside`) and the longest word under it
/// (`under`). Only the big sections stack; the studio's go from words to icons.
fn tab_form(big: bool, each: f32, glyph: f32, beside: f32, under: f32, small: f32) -> TabForm {
    if glyph + space::XS + beside + space::S <= each {
        TabForm::Beside
    } else if big && under + space::XS <= each {
        TabForm::Stacked
    } else if big && small + space::XS <= each {
        TabForm::Small
    } else {
        TabForm::Icons
    }
}

impl App {
    pub(super) fn tab_bar<'a>(&self, tabs: Vec<(char, &'static str, bool, Message)>, room: f32, look: TabLook) -> Element<'a, Message> {
        let accent = self.accent;
        let big = look == TabLook::Sections;
        let words: Vec<String> = tabs.iter().map(|t| if big { i18n::tr(t.1).to_string() } else { i18n::upper(i18n::tr(t.1)) }).collect();
        let (px, glyph_px, height) = if big { (ty::SUBTITLE, icon_size::M, size::PROFILE_TAB_H) } else { (ty::CAPTION, icon_size::S, size::TARGET) };
        let each = room / tabs.len().max(1) as f32;
        let widest = |px: f32| words.iter().map(|w| drawn_width(w, px, body_bold())).fold(0.0, f32::max);
        // Under the icon the words may take two lines, so only the longest word has to fit.
        let longest = |px: f32| words.iter().flat_map(|w| w.split_whitespace()).map(|w| drawn_width(w, px, body_bold())).fold(0.0, f32::max);
        let form = tab_form(big, each, glyph_px, widest(px), longest(ty::BODY), longest(ty::CAPTION));
        // Stacked words get one box, as high as the most lines any of them takes, so the icons stay on one line.
        let under = if form == TabForm::Small { ty::CAPTION } else { ty::BODY };
        let lines = if words.iter().any(|w| drawn_width(w, under, body_bold()) + space::XS > each) { 2.0 } else { 1.0 };
        let under_h = lines * iced::widget::text::LineHeight::default().to_absolute(iced::Pixels(under)).0;
        let thick = if big { stroke::TAB } else { stroke::RAIL };
        let chosen = tabs.iter().position(|t| t.2).map(|i| vec![i]);
        let mut strip = row![];
        for ((glyph, name, on, msg), words) in tabs.into_iter().zip(words) {
            // The one not chosen takes its colour from the button, which brightens it under the pointer.
            let mark = icon(glyph, glyph_px);
            let mark = if on { mark.color(accent) } else { mark };
            let label = |px: f32| {
                let label = text(words.clone()).size(px).font(body_bold()).wrapping(iced::widget::text::Wrapping::None);
                if on { label.color(accent) } else { label }
            };
            let top: Element<'a, Message> = match form {
                TabForm::Beside => row![mark, label(px)].spacing(space::XS).align_y(Alignment::Center).into(),
                TabForm::Stacked | TabForm::Small => {
                    let words = label(under).wrapping(iced::widget::text::Wrapping::Word).width(Length::Fill).align_x(iced::alignment::Horizontal::Center);
                    column![mark, container(words).height(Length::Fixed(under_h))].spacing(space::XXS).align_x(Alignment::Center).into()
                }
                TabForm::Icons => tip(mark, i18n::tr(name)),
            };
            let face = button(container(top).center_x(Length::Fill).center_y(Length::Fixed(height - thick)))
                .width(Length::FillPortion(1))
                .height(Length::Fixed(height))
                .padding(0.0)
                .on_press(msg);
            strip = strip.push(if big { face.link().style(tab_button(on)) } else { face.style(row_button(accent, false)) });
        }
        motion::sliding_line(strip, chosen, accent, thick)
    }

    /// Cards of songs (cover, title and artist, the song's actions, album and time): one look for the Songs page, the
    /// Profile and search.
    pub(super) fn song_rows<'a, 's>(&'a self, songs: impl Iterator<Item = &'s Song>, room: ListRoom) -> iced::widget::Column<'a, Message> {
        let mut list = column![].spacing(space::XS);
        for s in songs {
            list = list.push(self.song_row(s, room, Message::PlaySong(Box::new(s.clone())), SongRef::Plain(Box::new(s.clone()))));
        }
        list
    }

    /// The wash on a song's card: the pointer's, or a marked song's (playing, or its menu open).
    pub(super) fn card_wash(&self, id: &str, marked: bool) -> Option<f32> {
        if self.hover_song.as_deref() == Some(id) { Some(tint::HOVER) } else { marked.then_some(tint::CURRENT) }
    }

    /// A song as a little card. The whole card plays it; its buttons lie in the room kept for them just after the names,
    /// so they stay near the song however wide the page is.
    pub(super) fn song_card<'a>(&self, card: SongCard<'a>) -> Element<'a, Message> {
        let at_end = card.rest.is_empty();
        let slot = card.actions.as_ref().map_or(0.0, |_| card.actions_w);
        let mut line = row![row(card.lead).spacing(space::S).align_y(Alignment::Center)].spacing(space::S).align_y(Alignment::Center);
        if at_end {
            line = line.push(Space::new().width(Length::Fill));
        }
        if slot > 0.0 {
            line = line.push(Space::new().width(Length::Fixed(slot)));
        }
        for column in card.rest {
            line = line.push(column);
        }
        let face = button(container(line).center_y(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fixed(card.height))
            .padding([0.0, space::XS])
            .style(row_press(self.accent))
            .on_press(card.play);
        let face = tip(face, &card.words);
        let body: Element<'a, Message> = match card.actions {
            None => face,
            Some(buttons) => {
                let place = container(buttons).height(Length::Fixed(card.height)).align_y(Alignment::Center);
                let place = if at_end {
                    place.width(Length::Fill).align_x(Alignment::End).padding(Padding { right: space::XS, ..Padding::ZERO })
                } else {
                    place.padding(Padding { left: space::XS + card.lead_w + space::S, ..Padding::ZERO })
                };
                iced::widget::stack![face, place].into()
            }
        };
        container(body).style(card_face(self.accent, card.wash)).into()
    }

    /// What stands after a card's buttons: the album (none on the album's own page) and the length; short of room only the
    /// length, and nothing on a narrow page.
    pub(super) fn card_rest<'a>(&'a self, s: &Song, room: ListRoom, album: Option<f32>) -> Vec<Element<'a, Message>> {
        match (room.form, album) {
            (SongForm::Compact, _) => Vec::new(),
            (SongForm::Full, Some(w)) => vec![container(self.song_album_link(s, ty::BODY, w)).width(Length::Fill).into(), song_length(s.duration)],
            _ => vec![Space::new().width(Length::Fill).into(), song_length(s.duration)],
        }
    }

    /// One card of a song list: a click does `play`, a right-click and the actions open `menu`.
    pub(super) fn song_row<'a>(&'a self, s: &Song, room: ListRoom, play: Message, menu: SongRef) -> Element<'a, Message> {
        let lead = size::SONG_COVER + space::S;
        let (words, album) = room.widths(lead, 0.0);
        let card = SongCard {
            lead: vec![
                self.art(s.cover_art.as_deref(), size::SONG_COVER),
                container(clip::clip(column![self.song_title(s, pal().text_primary, words), self.song_artist_line(s, room, words)])).width(Length::Fixed(words)).into(),
            ],
            lead_w: lead + words,
            rest: self.card_rest(s, room, Some(album)),
            actions: Some(self.song_actions(s, menu.clone(), room)),
            actions_w: room.actions_w(),
            words: i18n::trf("Play “{}”", &[s.title.clone()]),
            play,
            wash: self.card_wash(&s.id, self.menu_on_plain(&s.id)),
            height: size::SONG_CARD_H,
        };
        mouse_area(self.song_card(card))
            .on_right_press(Message::SongMenu(menu))
            .on_enter(Message::HoverSong(Some(s.id.clone())))
            .on_exit(Message::HoverSongOff(s.id.clone()))
            .into()
    }

    pub(super) fn equalizer_widget(&self) -> Element<'_, Message> {
        let (w, h) = self.panel_inner(Item::Equalizer).map_or((size::EQUALIZER_W, 0.0), |r| (r.width, r.height));
        let accent = self.accent;
        let current = self.eq_name();
        let names: Vec<equalizer::ProfileName> = equalizer::all(&self.eq_profiles).into_iter().map(|p| equalizer::ProfileName(p.name)).collect();
        let selected = names.iter().find(|n| n.0 == current).cloned().or_else(|| Some(equalizer::ProfileName(current.clone())));
        let is_mine = self.eq_profiles.iter().any(|p| p.name == current);
        let switch = toggler(self.eq_on).size(size::SWITCH).on_toggle(|_| Message::EqToggle).style(switch_style(accent));
        // A full target around the small switch.
        let switch = button(switch).padding((size::TARGET - size::SWITCH) / 2.0).style(ghost_button(pal().text_secondary, pal().text_primary)).on_press(Message::EqToggle);
        let header = self.widget_header(Item::Equalizer, row![label(i18n::tr("Equalizer")), Space::new().width(Length::Fill), tip(switch, if self.eq_on { i18n::tr("Equalizer on") } else { i18n::tr("Equalizer off") })].align_y(Alignment::Center));
        let mut choose = row![
            iced::widget::pick_list(names, selected, Message::EqProfile)
                .text_size(ty::BODY)
                .width(Length::Fill)
                .padding(pick_padding()).style(pick_style(accent))
                .menu_style(pick_menu_style(accent)),
            tip(
                text_button(i18n::tr("SAVE"), accent, false).on_press(Message::OpenSaveEq),
                i18n::tr("Save these settings as a profile"),
            ),
        ]
        .spacing(space::XS)
        .align_y(Alignment::Center);
        if is_mine {
            choose = choose.push(self.item_action(ph::TRASH, false, i18n::tr("Delete this profile"), Some(Message::DeleteEqProfile)));
        }
        let strip_h = (h - size::LYRICS_HEADER_H - size::BUTTON_H - space::M - space::L).max(0.0);
        let col_w = ((w - 2.0 * space::L) / vizamba_audio::eq::BANDS as f32).max(1.0);
        let mut bands = row![].spacing(0.0).height(Length::Fixed(strip_h));
        for (i, f) in vizamba_audio::eq::FREQ_LABELS.iter().enumerate() {
            let db = self.eq_gains[i];
            let slider = iced::widget::vertical_slider(-vizamba_audio::eq::MAX_DB..=vizamba_audio::eq::MAX_DB, db, move |v| Message::EqBand(i, v))
                .step(0.5_f32)
                .default(0.0_f32)
                .width(size::EQ_SLIDER_W)
                .height(Length::Fill)
                .style(knob_slider_style(if self.eq_on { accent } else { pal().text_muted }));
            bands = bands.push(
                column![
                    text(format!("{}", db.round() as i32)).size(ty::CAPTION).color(if db == 0.0 { pal().text_secondary } else { pal().text_primary }).height(Length::Fixed(size::EQ_VALUE_H)),
                    slider,
                    text(*f).size(ty::CAPTION).color(pal().text_secondary).height(Length::Fixed(size::EQ_VALUE_H)),
                ]
                .spacing(space::XXS)
                .width(Length::Fixed(col_w))
                .align_x(Alignment::Center),
            );
        }
        column![
            header,
            container(choose).padding(Padding { left: space::L, right: space::L, bottom: space::M, ..Padding::ZERO }),
            container(bands).padding(Padding { left: space::L, right: space::L, ..Padding::ZERO }),
        ]
        .into()
    }

    /// Whether a visualizer is on screen: the widget, the shortcut's popup, or the full screen.
    pub(super) fn visualizer_shown(&self) -> bool {
        self.layout.has(Item::Visualizer) || self.dock_shows(Item::Visualizer) || (self.lyrics_full && self.full_viz)
    }

    pub(super) fn visualizer_running(&self) -> bool {
        self.visualizer_shown() && (self.player.is_some() && !(self.paused || self.finished) || !self.viz.silent())
    }

    /// One step of the visualizer: at most `viz::FPS` of them a second, one FFT each, and none while the widget is away.
    pub(super) fn step_visualizer(&mut self, dt: f32) {
        if !self.visualizer_shown() {
            return;
        }
        self.viz_acc += dt;
        if self.viz_acc < 1.0 / ui::theme::viz::FPS {
            return;
        }
        let dt = std::mem::take(&mut self.viz_acc);
        let playing = !(self.paused || self.finished) && self.player.is_some();
        let mut bands = [0.0f32; visualizer::BANDS];
        if let (Some(p), true) = (&self.player, playing) {
            p.scope(&mut self.viz_analyzer.samples);
            // Only what the chosen way draws is worked out: the wave needs no FFT, the rest share one.
            if self.viz_kind.needs_wave() {
                visualizer::wave_into(&self.viz_analyzer.samples, &mut self.viz.wave);
            } else {
                self.viz_analyzer.bands(p.device_rate as f32, &mut bands);
            }
        } else if self.viz_kind.needs_wave() {
            self.viz.wave.clear();
        }
        if self.viz_kind.needs_wave() {
            // The wave has no bands: its loudness is what the simplified state shows.
            let loud = self.viz.wave.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            bands = [loud; visualizer::BANDS];
        }
        self.viz.step(dt, &bands, self.animations);
    }

    pub(super) fn visualizer_pick(&self) -> Element<'_, Message> {
        tip(
            iced::widget::pick_list(viz::Kind::ALL, Some(self.viz_kind), Message::SetVisualizer)
                .text_size(ty::BODY)
                .width(Length::Fixed(pick_width(viz::Kind::ALL, ui::theme::viz::PICK_W)))
                .padding(pick_padding())
                .style(pick_style(self.accent))
                .menu_style(pick_menu_style(self.accent)),
            i18n::tr("Change how the sound is drawn"),
        )
    }

    /// The visualizer in place of the full-screen lyrics, in a box `w` by `h` with room round it.
    pub(super) fn full_visualizer(&self, w: f32, h: f32) -> Element<'_, Message> {
        let canvas = iced::widget::canvas(viz::VizCanvas { data: &self.viz, kind: self.viz_kind, colour: self.accent })
            .width(Length::Fixed((w - 2.0 * space::XL).max(0.0)))
            .height(Length::Fixed((h - 2.0 * space::XL).max(0.0)));
        container(canvas).padding(space::XL).into()
    }

    /// The full screen's visualizer, or its lyrics again: on (accent) or off.
    pub(super) fn full_visualizer_button(&self) -> Element<'_, Message> {
        let on = self.full_viz;
        tip(
            icon_button(ph::CHART_BAR, icon_size::S).style(ghost_button(if on { self.accent } else { pal().text_secondary }, pal().text_primary)).on_press(Message::ToggleFullViz),
            if on { i18n::tr("Show the lyrics") } else { i18n::tr("Show the visualizer") },
        )
    }

    pub(super) fn visualizer_widget(&self) -> Element<'_, Message> {
        let (w, h) = self.panel_inner(Item::Visualizer).map_or((size::VISUALIZER_W, 0.0), |r| (r.width, r.height));
        let name_w = (w - space::L - space::M - space::XS - pick_width(viz::Kind::ALL, ui::theme::viz::PICK_W) - self.shrink_room(Item::Visualizer)).max(space::XXL);
        let name = i18n::tr("Visualizer");
        let shown = fit(name, name_w / size::LABEL_TRACKING, ty::CAPTION);
        let header = self.widget_header(
            Item::Visualizer,
            row![
                cut_tip(name, &shown, label(&shown).wrapping(iced::widget::text::Wrapping::None)),
                Space::new().width(Length::Fill),
                self.visualizer_pick(),
            ]
            .align_y(Alignment::Center),
        );
        let body_h = (h - size::LYRICS_HEADER_H - space::L).max(0.0);
        let canvas = iced::widget::canvas(viz::VizCanvas { data: &self.viz, kind: self.viz_kind, colour: self.accent })
            .width(Length::Fixed((w - 2.0 * space::L).max(0.0)))
            .height(Length::Fixed(body_h));
        column![header, container(canvas).padding(Padding { left: space::L, right: space::L, bottom: space::L, ..Padding::ZERO })].into()
    }

    pub(super) fn geo(&self) -> layout::Geometry {
        self.layout.geometry_with(self.window, 0.0, stroke::HAIRLINE)
    }

    pub(super) fn column_cell(&self, item: Item) -> Element<'_, Message> {
        let Some(s) = self.layout.stacks.iter().find(|s| s.host == item) else { return self.section(item) };
        let (first, second) = if s.other_on_top { (s.other, s.host) } else { (s.host, s.other) };
        let portions = ui::theme::size::STACK_PORTIONS;
        let shown = self.geo().splits.iter().find(|(h, _)| *h == s.host).map_or(s.split, |(_, f)| *f);
        let top = ((shown * portions).round() as u16).clamp(1, portions as u16 - 1);
        let divider: Element<'_, Message> = hairline_h();
        column![
            self.section_dims(first, None, Some((Length::Fill, Length::FillPortion(top)))),
            divider,
            self.section_dims(second, None, Some((Length::Fill, Length::FillPortion(portions as u16 - top)))),
        ]
        .width(self.dims(item).0)
        .height(Length::Fill)
        .into()
    }

    pub(super) fn section_dims(&self, item: Item, size: Option<Size>, dims: Option<(Length, Length)>) -> Element<'_, Message> {
        let content = match item {
            Item::Sidebar => self.sidebar(),
            Item::Middle => self.middle(),
            Item::Queue => self.queue(),
            Item::Lyrics => self.lyrics_widget(),
            Item::Visualizer => self.visualizer_widget(),
            Item::Equalizer => self.equalizer_widget(),
            Item::Chat => self.party_widget(),
            Item::Bar => self.now_playing_bar(size.map_or_else(
                || self.layout.geometry(self.window, if self.edit { EDIT_GAP } else { 0.0 }).bar.width,
                |s| s.width,
            )),
        };
        let (w, h) = size.map_or_else(|| dims.unwrap_or_else(|| self.dims(item)), |s| (Length::Fixed(s.width), Length::Fixed(s.height)));
        if !self.edit {
            let c = container(content).width(w).height(h).clip(size.is_some());
            return if item == Item::Bar {
                container(stack![c].push_under(self.bar_glows())).width(w).height(h).into()
            } else if item == Item::Middle {
                let accent = self.accent;
                clickprobe::avoid(c.style(move |_| glass(accent)), self.dock_avoid.clone(), Message::DockProbed).into() // the page sits on a pane of glass (the wrapper tells the shortcut what is clickable under it)
            } else {
                c.into()
            };
        }

        let selected = self.selected == Some(item);
        let lifted = self.drag == Some(item);
        let accent = self.accent;
        let inner = container(content).width(Length::Fill).height(Length::Fill);
        // The page owns its own grab area (its header has the Done button).
        let mut layers: Vec<Element<'_, Message>> = vec![inner.into()];
        if item != Item::Middle {
            layers.push(self.grab_overlay(item));
        }
        layers.push(
            container(Space::new())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| edit_outline(accent, selected, lifted))
                .into(),
        );
        let body: Element<'_, Message> = stack(layers).into();
        container(body).width(w).height(h).clip(true).into()
    }

    /// Disabled things show the "not allowed" cursor instead of doing nothing silently.
    /// Does a song follow the one that plays (the Next button can be used)?
    pub(super) fn bar_has_next(&self) -> bool {
        self.player.is_none() || self.queue.peek_next(false).is_some()
    }
}

#[cfg(test)]
mod tab_tests {
    use super::*;

    #[test]
    fn tabs_keep_their_words_as_long_as_they_can() {
        assert_eq!(tab_form(true, 300.0, 20.0, 130.0, 100.0, 80.0), TabForm::Beside);
        assert_eq!(tab_form(true, 120.0, 20.0, 130.0, 100.0, 80.0), TabForm::Stacked);
        assert_eq!(tab_form(true, 100.0, 20.0, 130.0, 100.0, 80.0), TabForm::Small);
        assert_eq!(tab_form(true, 80.0, 20.0, 130.0, 100.0, 80.0), TabForm::Icons);
        assert_eq!(tab_form(false, 120.0, 16.0, 130.0, 0.0, 0.0), TabForm::Icons);
    }
}

/// What a song's card shows.
pub(super) struct SongCard<'a> {
    /// The index, the cover and the names, and how wide they are together.
    pub lead: Vec<Element<'a, Message>>,
    pub lead_w: f32,
    /// The album, plays and length; none on a narrow page.
    pub rest: Vec<Element<'a, Message>>,
    pub actions: Option<Element<'a, Message>>,
    /// The room kept for them (`ListRoom::actions_w`).
    pub actions_w: f32,
    /// The card's tooltip.
    pub words: String,
    pub play: Message,
    pub wash: Option<f32>,
    pub height: f32,
}

/// The number before a card's names, in a list with an order; in the accent while that song plays.
pub(super) fn card_index<'a>(number: String, playing: Option<Color>) -> Element<'a, Message> {
    container(text(number).size(ty::CAPTION).color(playing.unwrap_or(pal().text_secondary))).width(Length::Fixed(size::INDEX_W)).into()
}

/// A card's last column: how long the song is.
pub(super) fn song_length<'a>(seconds: Option<u32>) -> Element<'a, Message> {
    text(mmss(seconds.unwrap_or(0))).size(ty::CAPTION).color(pal().text_secondary).width(Length::Fixed(size::TIME_W)).into()
}

/// The face of a song's card, and of any card like it: a raised surface with a hairline, or a wash of the accent.
pub(super) fn card_face(accent: Color, wash: Option<f32>) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(match wash {
            Some(a) => alpha(accent, a),
            None => alpha(pal().text_primary, tint::SURFACE),
        })),
        border: iced::Border { color: alpha(pal().text_primary, tint::EDGE_OFF), width: stroke::HAIRLINE, radius: cover_radius(size::SONG_CARD_H).into() },
        ..Default::default()
    }
}

#[cfg(test)]
mod card_tests {
    use super::*;

    #[test]
    fn a_song_cards_buttons_stay_near_its_names() {
        let lead = size::SONG_COVER + space::S;
        for content in [460.0, 660.0, 900.0, 1600.0, 2600.0] {
            let room = ListRoom::page(content);
            let (words, album) = room.widths(lead, 0.0);
            assert!(words <= size::SONG_TEXT_W, "{content}: the buttons start {words} past the cover");
            assert!(album > 0.0, "{content}: everything fits");
        }
        // On a compact page the names take what one button leaves.
        assert_eq!(ListRoom::page(400.0).widths(lead, 0.0).0, 400.0 - 2.0 * space::XS - lead - space::S - size::TARGET);
    }
}
