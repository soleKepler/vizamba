use iced::widget::column;
use iced::Border;

use super::*;
use crate::ui::palette::{self, readable_on};
use crate::ui::theme::fan as theme_fan;

pub(super) struct HomeView {
    /// Which covers All songs and Favourites get (the same while the program runs), and which Surprise me does (anew
    /// after each press).
    seed: u64,
    pub(super) surprise: u64,
    /// The covers on the cards, in the cards' order.
    pub(super) cards: [Vec<String>; 3],
    /// The album card the pointer is on, by the album's id.
    pointed: Option<String>,
}

impl Default for HomeView {
    fn default() -> Self {
        let seed = playlist::fresh_seed();
        HomeView { seed, surprise: seed.rotate_left(u32::BITS), cards: Default::default(), pointed: None }
    }
}

#[derive(Debug, Clone)]
pub(super) enum Msg {
    /// The pointer came onto (true) or left (false) an album's card.
    AlbumHover(String, bool),
    /// The Home albums choice (Settings > Appearance > Colour and motion): applied at once.
    Albums(home::HomeAlbums),
    /// The shuffle cards' look (same place): applied at once.
    Cards(home::HomeCards),
}

fn up(m: Msg) -> Message {
    Message::HomeView(m)
}

impl App {
    pub(super) fn home_view_update(&mut self, m: Msg) {
        match m {
            Msg::Albums(to) => {
                if self.home_albums == to {
                    return;
                }
                self.home_albums = to;
                // The other look starts from its first album, standing still.
                let i = home::Carousel::Albums.index();
                (self.carousel_sel[i], self.carousel_from[i], self.carousel_pos[i], self.carousel_t[i]) = (0, 0.0, 0.0, 1.0);
                self.home_view.pointed = None;
            }
            Msg::Cards(to) => {
                if self.home_cards == to {
                    return;
                }
                self.home_cards = to;
                // The covers dealt are as many as the look wants.
                self.deal_cards();
                self.request_covers();
            }
            Msg::AlbumHover(id, true) => self.home_view.pointed = Some(id),
            Msg::AlbumHover(id, false) => {
                if self.home_view.pointed.as_deref() == Some(id.as_str()) {
                    self.home_view.pointed = None;
                }
            }
        }
    }

    /// Whether Home itself is what is on screen.
    fn home_showing(&self) -> bool {
        self.window_id.is_some() && self.nav == Nav::Home && self.has_pages() && !self.needs_setup() && !self.sub_page_open() && self.search.trim().is_empty() && !self.edit && !self.home_focus && !self.lyrics_full
    }

    /// Called on every tick: a card that went from under the pointer (another page, a dialog) never says so.
    pub(super) fn home_tick(&mut self) {
        if self.home_view.pointed.is_some() && !self.home_showing() {
            self.home_view.pointed = None;
        }
    }

    pub(super) fn classic_albums_view(&self) -> Element<'_, Message> {
        let items: Vec<CarouselItem> = self
            .home_albums()
            .into_iter()
            .map(|a| CarouselItem {
                snippet: None,
                title: a.name.clone(),
                subtitle: a.artist.clone().unwrap_or_default(),
                cover: a.cover_art.clone(),
                fallback: None,
                playlist: None,
                open: Message::OpenAlbumPage(a.id.clone()),
            })
            .collect();
        self.carousel_row(home::Carousel::Albums, items, true, None, false)
    }

    /// The most played albums as a row of cards (the cover cards' look, one for each album): a click opens the album.
    pub(super) fn album_cards_view(&self) -> Element<'_, Message> {
        let mut colours = Vec::new();
        let items: Vec<CarouselItem> = self
            .home_albums()
            .into_iter()
            .map(|a| {
                colours.push(a.cover_art.as_ref().and_then(|c| self.cover_accents.get(c).copied()));
                let mut about: Vec<String> = a.artist.iter().cloned().collect();
                match self.home_data.album_plays.get(&a.id) {
                    Some(1) => about.push(i18n::tr("1 play").to_string()),
                    Some(n) => about.push(i18n::trf("{} plays", &[n.to_string()])),
                    None => {}
                }
                CarouselItem { snippet: None, title: a.name.clone(), subtitle: about.join(" · "), cover: a.cover_art.clone(), fallback: None, playlist: None, open: Message::OpenAlbumPage(a.id.clone()) }
            })
            .collect();
        self.carousel_row(home::Carousel::Albums, items, false, Some(colours), true)
    }

    /// One album's card in the row: its cover, then its name and its artist and plays, on the fill that rises into the
    /// cover's colour. `words` (0 to 1) is how much of its words are seen: they fade where the card reaches the row's
    /// edge, so no letter is cut in two.
    pub(super) fn album_card<'a>(&'a self, item: &CarouselItem, picture: Element<'a, Message>, colour: Option<Color>, words: f32) -> Element<'a, Message> {
        let (width, high) = (size::ALBUM_CARD_W, size::ALBUM_CARD_W + size::ALBUM_CARD_TEXT_H);
        let room = width - 2.0 * space::S;
        let (name, about) = (fit(&item.title, room, ty::SUBTITLE), fit(&item.subtitle, room, ty::CAPTION));
        // The words sit at the bottom, where the fill is the card's colour at its strongest; they are moved until they read on it.
        let under = fill_under(colour, tint::CARD);
        let strong = alpha(readable_on(pal().text_primary, under, palette::WORDS_ON_FILL), words);
        let soft = alpha(readable_on(mix_colour(pal().text_secondary, pal().text_primary, tint::ON_WASH), under, palette::WORDS_ON_FILL), words);
        let content = column![
            picture,
            Space::new().height(Length::Fixed(space::XS)),
            column![
                text(name).size(ty::SUBTITLE).font(title_font()).color(strong).wrapping(iced::widget::text::Wrapping::None),
                text(about).size(ty::CAPTION).color(soft).wrapping(iced::widget::text::Wrapping::None),
            ]
            .spacing(space::XXS),
        ]
        .padding(space::S);
        let pointed = self.home_view.pointed.as_deref().is_some_and(|id| matches!(&item.open, Message::OpenAlbumPage(open) if open == id));
        let id = match &item.open {
            Message::OpenAlbumPage(id) => id.clone(),
            _ => String::new(),
        };
        let card = container(content).width(Length::Fixed(width)).height(Length::Fixed(high)).style(move |_| {
            let raised = pal().bg_raised;
            container::Style {
                background: Some(match colour.filter(|_| pal().gradients) {
                    // The fill rises into the card's colour, as the cover cards' does.
                    Some(c) => Background::Gradient(
                        iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI)).add_stop(0.0, raised).add_stop(1.0, mix_colour(raised, c, tint::CARD)).into(),
                    ),
                    None => Background::Color(raised),
                }),
                border: Border {
                    color: match (colour, pointed) {
                        (Some(c), true) => on_theme(c),
                        (None, true) => pal().border_hover,
                        _ => pal().border_strong,
                    },
                    width: pal().frame,
                    radius: pal().soft.into(),
                },
                ..Default::default()
            }
        });
        mouse_area(card).on_enter(up(Msg::AlbumHover(id.clone(), true))).on_exit(up(Msg::AlbumHover(id, false))).into()
    }

    /// Deal the covers on the cards: All songs' and Surprise me's from the library's albums, Favourites' from the
    /// favourite songs. Called when one of those may have changed, never from the view, or they would not stay put.
    pub(super) fn deal_cards(&mut self) {
        let Some(lib) = self.library.clone() else {
            self.home_view.cards = Default::default();
            return;
        };
        let most = self.home_cards.covers();
        let albums = |seed| {
            let covers = lib.albums.iter().filter(|a| !self.avoided.album(a)).filter_map(|a| a.cover_art.as_deref());
            home::deal_covers(covers.map(|c| (c, c)), seed, most)
        };
        let all = albums(self.home_view.seed);
        let surprise = albums(self.home_view.surprise);
        // One cover for an album, however many of its songs are favourites.
        let liked = lib.favourite_songs(&self.favourites).into_iter().filter(|s| !self.avoided.song(s));
        let liked = liked.filter_map(|s| s.cover_art.as_deref().map(|c| (s.album_id.as_deref().unwrap_or(c), c)));
        let liked = home::deal_covers(liked, self.home_view.seed, most);
        self.home_view.cards = [all, liked, surprise];
    }

    /// A picture card, the same builder for Home, for the examples in Settings and for the genres: an ordinary card (a button)
    /// that never moves, its covers fanned or all over its picture part, and under a line its icon, name and count.
    pub(super) fn shuffle_card<'a>(&'a self, spec: CardSpec) -> Element<'a, Message> {
        let CardSpec { glyph, title, detail, press, shape: (width, height, lead), covers, colour, look } = spec;
        let usable = press.is_some();
        // Everything on a card that cannot be used is dimmed together.
        let (mark, strong, soft) = if usable { (self.accent, pal().text_primary, pal().text_secondary) } else { [pal().text_disabled; 3].into() };
        // The leading card ranks first: its name is one step larger.
        let name_size = if lead { ty::TITLE } else { ty::SUBTITLE };
        let words_w = (width - 2.0 * space::S - glyph.map_or(0.0, |_| icon_size::L + space::S)).max(0.0);
        let line = |t: &str, size: f32, font: iced::Font, colour: Color| {
            let shown = fit(t, words_w, size);
            cut_tip(t, &shown, text(shown.clone()).size(size).font(font).color(colour).wrapping(iced::widget::text::Wrapping::None))
        };
        let words = column![line(&title, name_size, title_font(), strong), line(&detail, ty::CAPTION, body_font(), soft)];
        let foot = row![].push(glyph.map(|g| icon(g, icon_size::L).color(mark))).push(words).spacing(space::S).align_y(Alignment::Center);
        let frame = pal().frame;
        let body = column![
            Space::new().height(Length::Fill),
            container(Space::new()).width(Length::Fill).height(Length::Fixed(frame)).style(|_| container::Style { background: Some(Background::Color(pal().border_strong)), ..Default::default() }),
            container(foot).width(Length::Fill).height(Length::Fixed(size::KIND_FOOT_H - frame)).align_y(Alignment::Center).padding([0.0, space::S]),
        ];
        let colour = colour.filter(|_| usable);
        let button = button(body)
            .width(Length::Fill)
            .height(Length::Fixed(height))
            .padding(0.0)
            .style(cover_card_style(colour, self.accent, 1.0 - size::KIND_FOOT_H / height))
            .on_press_maybe(press);
        let card: Element<'a, Message> = match look {
            home::HomeCards::Mosaic if usable && !covers.is_empty() => motion::mosaic::mosaic(button, covers, colour.unwrap_or(self.accent), usable, size::KIND_FOOT_H).into(),
            _ => motion::fan::fanned(button, covers, usable, size::KIND_FOOT_H).into(),
        };
        container(card).width(Length::Fixed(width)).into()
    }

    /// The Shuffle section: three cards that start music without choosing an album or a song. All songs is the leading card:
    /// on a wide page it stands large at the left with Favourites and Surprise me stacked beside it; on a regular page it
    /// spans the width with the two others side by side under it; on a compact page the three are one column. They never
    /// move; each holds a small fan of its albums' covers that spreads while the pointer is on the card.
    pub(super) fn shuffle_cards(&self) -> Element<'_, Message> {
        let songs = self.library.as_ref().map_or(0, |l| l.songs.len());
        let has_albums = self.library.as_ref().is_some_and(|l| !l.albums.is_empty());
        let content_w = self.page_content_width();
        let plan = shuffle_plan(content_w);
        // The card's colour is the front cover's, the upright one on top of the fan, and no two cards look alike: another of
        // the card's covers comes to the front, or the colour is turned.
        let usable = [songs > 0, self.liked() > 0, has_albums];
        let fans: [Option<Vec<Option<Color>>>; 3] = std::array::from_fn(|i| usable[i].then(|| self.home_view.cards[i].iter().take(3).map(|c| self.cover_accents.get(c).copied()).collect()));
        let colours = spread_colours(&fans, usize::MAX);
        let card = |i: usize, glyph: char, title: &str, detail: String, press: Option<Message>, shape: (f32, f32, bool)| -> Element<'_, Message> {
            let mut covers: Vec<Option<iced::widget::image::Handle>> = self.home_view.cards[i].iter().map(|c| self.covers.get(c).cloned()).collect();
            let (chosen, colour) = colours[i];
            // The mosaic keeps its covers where they lie; only the fan brings one forward.
            if let Some(front) = motion::fan::front(covers.len().min(3)).filter(|_| self.home_cards == home::HomeCards::Fanned) {
                if chosen < covers.len() {
                    covers.swap(front, chosen);
                }
            }
            self.shuffle_card(CardSpec { glyph: Some(glyph), title: title.to_string(), detail, press, shape, covers, colour, look: self.home_cards })
        };
        let all = card(0, ph::SHUFFLE, i18n::tr("All songs"), if songs > home::SHUFFLE_QUEUE_MAX { format!("{}  ·  {}", count(songs, "song"), i18n::trf("{} at a time", &[i18n::number(home::SHUFFLE_QUEUE_MAX as u64)])) } else { count(songs, "song") }, (songs > 0).then_some(Message::ShuffleLibrary), plan.lead);
        let liked = card(1, ph::STAR, i18n::tr("Favourites"), count(self.liked(), "song"), (self.liked() > 0).then_some(Message::ShuffleFavourites), plan.side);
        let surprise = card(2, ph::DICE_FIVE, i18n::tr("Surprise me"), i18n::tr("A random album").to_string(), has_albums.then_some(Message::SurpriseAlbum), plan.side);
        match plan.arrangement {
            Arrangement::LeadAndStack => row![all, column![liked, surprise].spacing(space::M)].spacing(space::M).into(),
            Arrangement::LeadOverPair => column![all, row![liked, surprise].spacing(space::M)].spacing(space::M).into(),
            Arrangement::Column => column![all, liked, surprise].spacing(space::M).into(),
        }
    }
}

/// What a picture card is made from.
pub(super) struct CardSpec {
    /// The icon before its name; a genre has none.
    pub glyph: Option<char>,
    pub title: String,
    pub detail: String,
    /// What a click does; none makes the card unusable (faded, no covers).
    pub press: Option<Message>,
    /// Its width, its height and whether it leads.
    pub shape: (f32, f32, bool),
    pub covers: Vec<Option<iced::widget::image::Handle>>,
    pub colour: Option<Color>,
    pub look: home::HomeCards,
}

/// `n` things numbered down `cols` columns, each as long as the one before it or one shorter.
pub(super) fn down_columns(n: usize, cols: usize) -> Vec<Vec<usize>> {
    let long = n.div_ceil(cols.max(1)).max(1);
    (0..n).collect::<Vec<_>>().chunks(long).map(<[usize]>::to_vec).collect()
}

/// How the three shuffle cards lie on a page of this width, and each one's width, height and whether it leads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Arrangement {
    /// Wide: the leading card at the left, as high as the two others stacked at its right.
    LeadAndStack,
    /// Regular: the leading card across the page, the two others side by side under it.
    LeadOverPair,
    /// Compact: one column.
    Column,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ShufflePlan {
    pub arrangement: Arrangement,
    /// (width, height, leads) of the leading card and of each of the others.
    pub lead: (f32, f32, bool),
    pub side: (f32, f32, bool),
}

pub(super) fn shuffle_plan(content_w: f32) -> ShufflePlan {
    let (h, gap) = (size::SHUFFLE_CARD_H, space::M);
    match bp::of(content_w) {
        bp::Width::Wide => {
            let room = content_w - gap;
            let lead_w = (room * size::SHUFFLE_LEAD_SHARE).floor();
            ShufflePlan { arrangement: Arrangement::LeadAndStack, lead: (lead_w, 2.0 * h + gap, true), side: (room - lead_w, h, false) }
        }
        bp::Width::Regular => ShufflePlan { arrangement: Arrangement::LeadOverPair, lead: (content_w, size::SHUFFLE_LEAD_H, true), side: ((content_w - gap) / 2.0, h, false) },
        bp::Width::Compact => ShufflePlan { arrangement: Arrangement::Column, lead: (content_w, h, true), side: (content_w, h, false) },
    }
}

/// The fill under a card's words: the raised surface with the card's colour `share` of the way in (flat with Gradients off).
fn fill_under(colour: Option<Color>, share: f32) -> Color {
    match colour.filter(|_| pal().gradients) {
        Some(c) => mix_colour(pal().bg_raised, c, share),
        None => pal().bg_raised,
    }
}

/// Which of each card's covers stands in front (an index into its colours) and the colour the card takes, so that no card
/// looks like the ones before it that it touches: the one at its left and the one above in a grid of `columns` (with
/// `usize::MAX`, every one before it). `fans` holds, for each card that can be used, the colours of the covers in its fan (none
/// where a cover has not arrived). A card whose front cover has no colour gets none. The front cover keeps its place unless
/// its colour is close to a neighbour's; then another cover of the fan that differs comes forward, and only when none does is
/// the colour itself turned.
pub(super) fn spread_colours(fans: &[Option<Vec<Option<Color>>>], columns: usize) -> Vec<(usize, Option<Color>)> {
    let mut out: Vec<(usize, Option<Color>)> = Vec::with_capacity(fans.len());
    for (i, fan) in fans.iter().enumerate() {
        let fan = fan.as_deref().unwrap_or_default();
        let front = motion::fan::front(fan.len()).unwrap_or(0);
        let own = |at: usize| fan.get(at).copied().flatten();
        // A card whose front cover has no colour (none yet, or none at all) stays plain and takes none from the others.
        let Some(base) = own(front) else {
            out.push((front, None));
            continue;
        };
        let near = |k: usize| columns == usize::MAX || (k + 1 == i && !i.is_multiple_of(columns)) || k + columns == i;
        let far = |c: Color| (0..i).filter(|k| near(*k)).filter_map(|k| out[k].1).all(|t| colour_apart(c, t) >= theme_fan::HUE_NEAR);
        let (at, colour) = if far(base) {
            (front, base)
        } else if let Some((at, c)) = (0..fan.len()).filter_map(|at| own(at).map(|c| (at, c))).find(|(_, c)| far(*c)) {
            (at, c)
        } else {
            let turns = [theme_fan::HUE_TURN, -theme_fan::HUE_TURN, 2.0 * theme_fan::HUE_TURN, -2.0 * theme_fan::HUE_TURN];
            let turned = turns.map(|by| turned_hue(base, by));
            (front, turned.into_iter().find(|c| far(*c)).unwrap_or(turned[0]))
        };
        out.push((at, Some(colour)));
    }
    out
}

/// How many degrees of hue lie between two colours; greys are all alike, and unlike any colour.
fn colour_apart(a: Color, b: Color) -> f32 {
    let (ha, sa, _) = crate::accent::rgb_to_hsl(a.r, a.g, a.b);
    let (hb, sb, _) = crate::accent::rgb_to_hsl(b.r, b.g, b.b);
    match (sa < theme_fan::GREY, sb < theme_fan::GREY) {
        (true, true) => 0.0,
        (false, false) => {
            let d = (ha - hb).rem_euclid(360.0);
            d.min(360.0 - d)
        }
        _ => 180.0,
    }
}

/// `c` with its hue turned `by` degrees; a grey gets some colour, or turning it would change nothing.
fn turned_hue(c: Color, by: f32) -> Color {
    let (h, s, l) = crate::accent::rgb_to_hsl(c.r, c.g, c.b);
    crate::theme::hsl(h + by, s.max(theme_fan::TURNED_SATURATION), l)
}

fn cover_card_style(colour: Option<Color>, accent: Color, split: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let palette = pal();
        let (hovered, pressed) = (matches!(status, button::Status::Hovered), matches!(status, button::Status::Pressed));
        let raised = palette.bg_raised;
        let tone = colour.filter(|_| palette.gradients);
        let top = match (tone, pressed) {
            (Some(c), _) => mix_colour(raised, c, if pressed { tint::CARD_PRESSED } else { tint::CARD }),
            (None, true) => mix_colour(raised, accent, tint::SOFT_PRESSED),
            (None, false) => raised,
        };
        let from = if tone.is_some() { raised } else { top };
        let foot = if pressed { mix_colour(palette.bg_base, colour.unwrap_or(accent), tint::HOVER) } else { palette.bg_base };
        // The step from one to the other lies under the card's own line.
        let ground = iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI)).add_stop(0.0, from).add_stop(split, top).add_stop((split + tint::CARD_STEP).min(1.0), foot).add_stop(1.0, foot);
        let line = match (hovered || pressed, tone) {
            (true, Some(c)) => on_theme(c),
            (true, None) => palette.border_hover,
            _ => palette.border_strong,
        };
        button::Style { background: Some(Background::Gradient(ground.into())), text_color: palette.text_primary, border: Border { color: line, width: palette.frame, radius: palette.soft.into() }, shadow: Default::default(), snap: true }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_album_card_is_high_enough_for_its_cover_and_two_lines() {
        let line = |size: f32| (size * 1.3).ceil();
        let cover = size::ALBUM_CARD_W - 2.0 * space::S;
        let needs = 2.0 * space::S + cover + space::XS + line(ty::SUBTITLE) + space::XXS + line(ty::CAPTION);
        assert!(size::ALBUM_CARD_W + size::ALBUM_CARD_TEXT_H >= needs, "{needs}");
        // On the grid, like everything else.
        assert_eq!((size::ALBUM_CARD_W + size::ALBUM_CARD_TEXT_H) % space::XXS, 0.0);
    }

    #[test]
    fn songs_are_numbered_down_the_columns() {
        assert_eq!(down_columns(6, 2), [vec![0, 1, 2], vec![3, 4, 5]]);
        assert_eq!(down_columns(5, 2), [vec![0, 1, 2], vec![3, 4]]);
        assert_eq!(down_columns(3, 1), [vec![0, 1, 2]]);
        assert_eq!(down_columns(1, 2), [vec![0]], "no empty column");
    }

    #[test]
    fn no_neighbours_in_one_colour() {
        // Twelve genres whose covers are all one hue, in a grid of four.
        let one = Color::from_rgb(0.7, 0.4, 0.2);
        for (cards, columns) in [(12, 4), (11, 3), (7, 2)] {
            let out = spread_colours(&vec![Some(vec![Some(one); 3]); cards], columns);
            let of = |i: usize| out[i].1.unwrap();
            for i in 0..cards {
                if i % columns > 0 {
                    assert!(colour_apart(of(i), of(i - 1)) >= theme_fan::HUE_NEAR - 0.01, "{i} beside {}", i - 1);
                }
                if i >= columns {
                    assert!(colour_apart(of(i), of(i - columns)) >= theme_fan::HUE_NEAR - 0.01, "{i} under {}", i - columns);
                }
            }
        }
    }

    #[test]
    fn zero_one_and_two_covers_make_a_card() {
        let c = Color::from_rgb(0.7, 0.4, 0.2);
        let out = spread_colours(&[Some(vec![]), Some(vec![Some(c)]), Some(vec![None, None]), None], 4);
        assert_eq!(out, vec![(0, None), (0, Some(c)), (1, None), (0, None)]);
    }

    #[test]
    fn a_cards_foot_leaves_room_for_the_covers() {
        for high in [size::SHUFFLE_CARD_H, size::SHUFFLE_LEAD_H, 2.0 * size::SHUFFLE_CARD_H + space::M, size::SHUFFLE_PREVIEW_H] {
            assert!(high - size::KIND_FOOT_H >= size::KIND_FOOT_H, "{high}");
        }
        let line = |size: f32| (size * 1.3).ceil();
        assert!(line(ty::TITLE) + space::XXS + line(ty::CAPTION) <= size::KIND_FOOT_H, "the leading card's two lines fit its foot");
    }

    #[test]
    fn no_two_shuffle_cards_look_alike() {
        let (purple, pink, green, grey) = (Color::from_rgb(0.6, 0.2, 0.8), Color::from_rgb(0.62, 0.22, 0.8), Color::from_rgb(0.2, 0.8, 0.3), Color::from_rgb(0.5, 0.5, 0.5));
        let alike = |a: Color, b: Color| colour_apart(a, b) < theme_fan::HUE_NEAR;
        let card_colours = |fans: &[Option<Vec<Option<Color>>>; 3]| -> [(usize, Option<Color>); 3] { spread_colours(fans, usize::MAX).try_into().unwrap() };
        let apart = |out: &[(usize, Option<Color>); 3]| { let [a, b, c] = out.map(|c| c.1.unwrap()); !alike(a, b) && !alike(a, c) && !alike(b, c) };
        // Different fronts stay as they are.
        let front = motion::fan::front(3).unwrap();
        let fan = |c: Color| Some(vec![Some(c); 3]);
        let red = Color::from_rgb(0.9, 0.1, 0.1);
        assert_eq!(card_colours(&[fan(purple), fan(green), fan(red)]).map(|c| c.1), [Some(purple), Some(green), Some(red)]);
        // A cover of the fan that differs comes forward before any colour is made up.
        let mut second = vec![Some(pink); 3];
        let other = (front + 1) % 3;
        second[other] = Some(green);
        let out = card_colours(&[fan(purple), Some(second), fan(red)]);
        assert_eq!(out[1], (other, Some(green)));
        // All one colour: the second and third are turned.
        for fans in [[fan(purple), fan(purple), fan(purple)], [fan(grey), fan(grey), fan(grey)]] {
            let out = card_colours(&fans);
            assert!(apart(&out), "{out:?}");
        }
        // No colour arrived, or no covers: no colour is made up.
        assert_eq!(card_colours(&[Some(vec![None; 3]), Some(vec![None; 3]), Some(Vec::new())]).map(|c| c.1), [None; 3]);
        // A card that cannot be used, or has no colour, takes none away from the others.
        assert_eq!(card_colours(&[None, fan(purple), fan(green)])[1].1, Some(purple));
        assert_eq!(card_colours(&[Some(vec![None; 3]), fan(purple), fan(green)])[1].1, Some(purple));
    }

    #[test]
    fn the_shuffle_cards_fill_the_page_in_every_arrangement() {
        for w in [360.0, 439.0, 440.0, 600.0, 719.0, 720.0, 1000.0, 1600.0] {
            let p = shuffle_plan(w);
            match p.arrangement {
                Arrangement::LeadAndStack => {
                    assert!(w >= bp::WIDE_W);
                    // The lead is as high as the two others and the gap between them, and the row ends where the page does.
                    assert_eq!(p.lead.1, 2.0 * p.side.1 + space::M);
                    assert!((p.lead.0 + space::M + p.side.0 - w).abs() < 1.0, "{w}");
                    assert!(p.lead.0 > p.side.0, "the leading card is the larger");
                }
                Arrangement::LeadOverPair => {
                    assert!((bp::COMPACT_W..bp::WIDE_W).contains(&w));
                    assert_eq!(p.lead.0, w);
                    assert!((2.0 * p.side.0 + space::M - w).abs() < 0.01);
                    assert!(p.side.0 >= size::SHUFFLE_CARD_MIN_W / 2.0, "a small card keeps room for its icon and fan at {w}");
                }
                Arrangement::Column => {
                    assert!(w < bp::COMPACT_W);
                    assert_eq!((p.lead.0, p.side.0), (w, w));
                }
            }
            assert!(p.lead.2 && !p.side.2);
        }
    }
}
