use iced::advanced::image::{self as raster, Handle};
use iced::advanced::widget::Tree;
use iced::advanced::{layout, mouse, renderer, Layout, Widget};
use iced::widget::{column, row, stack};
use iced::{Radians, Rectangle, Renderer};

use super::*;

/// How much of a song its card shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SongForm {
    /// Number, cover, names, the song's buttons, album and length.
    Full,
    /// Number, cover, names, one button with the song's menu, and the length: a list in a column of a page.
    Short,
    /// Cover, names and the one button: a narrow page.
    Compact,
}

/// The room a list of songs has, and what its cards show in it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ListRoom {
    pub w: f32,
    pub form: SongForm,
}

impl ListRoom {
    /// A list as wide as the page's content.
    pub fn page(w: f32) -> ListRoom {
        ListRoom { w, form: if bp::of(w) == bp::Width::Compact { SongForm::Compact } else { SongForm::Full } }
    }

    /// A list in a column of a page.
    pub fn column(w: f32) -> ListRoom {
        let form = if w >= size::SONG_FULL_W {
            SongForm::Full
        } else if w >= size::SONG_SHORT_W {
            SongForm::Short
        } else {
            SongForm::Compact
        };
        ListRoom { w, form }
    }

    /// Does a card have its number and its length at the end?
    pub fn roomy(self) -> bool {
        self.form != SongForm::Compact
    }

    /// The room a card keeps for its buttons: one, or the three and the avoided mark.
    pub fn actions_w(self) -> f32 {
        if self.form == SongForm::Full { size::ROW_ACTIONS_W - space::XS } else { size::TARGET }
    }

    /// What stands before the names of a list with an order: the number and, with `cover`, the cover, each with its gap.
    pub fn lead(self, cover: bool) -> f32 {
        (if self.roomy() { size::INDEX_W + space::S } else { 0.0 }) + if cover { size::SONG_COVER + space::S } else { 0.0 }
    }

    /// The width of the names and of the album in cards with `lead` before the names and `extra` columns before the time.
    pub fn widths(self, lead: f32, extra: f32) -> (f32, f32) {
        let inside = self.w - 2.0 * space::XS - lead - self.actions_w();
        match self.form {
            SongForm::Compact => ((inside - space::S).max(space::XXL), 0.0),
            SongForm::Short => ((inside - 2.0 * space::S - size::TIME_W - extra).max(space::XXL), 0.0),
            SongForm::Full => {
                let rest = size::TIME_W + space::S + extra;
                let shared = inside - 2.0 * space::S - rest;
                let words = (shared * size::SONG_TEXT_SHARE).clamp(space::XXL, size::SONG_TEXT_W);
                (words, (shared - words).max(0.0))
            }
        }
    }
}

/// How many columns a grid of wide pictures or picture cards has on `content_w`.
pub(super) fn grid_columns(content_w: f32) -> usize {
    (((content_w + space::M) / (size::GRID_MIN_W + space::M)) as usize).max(2)
}

/// The part of a picture `w` by `h` that fills a box of `box_w` by `box_h`, never stretched: (x, y, width, height). What is too
/// high is cut from a sixth of the way down, where a portrait's face is; what is too wide loses both sides evenly.
pub(super) fn wide_cut(w: u32, h: u32, box_w: f32, box_h: f32) -> (u32, u32, u32, u32) {
    vizamba_core::pictures::across_fit(w, h, box_w, box_h, f32::INFINITY).unwrap_or((0, 0, w.max(1), h.max(1)))
}

/// A picture that fills `w` by `h` by `wide_cut`.
struct WideArt {
    handle: Handle,
    size: Size,
    corners: iced::border::Radius,
}

impl<Message> Widget<Message, Theme, Renderer> for WideArt {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.size.width), Length::Fixed(self.size.height))
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, self.size.width, self.size.height)
    }

    fn draw(&self, _tree: &Tree, renderer: &mut Renderer, _theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, _cursor: mouse::Cursor, viewport: &Rectangle) {
        use raster::Renderer as _;
        let bounds = layout.bounds();
        let Some(seen) = bounds.intersection(viewport) else { return };
        let Some(real) = renderer.measure_image(&self.handle).filter(|s| s.width > 0 && s.height > 0) else { return };
        let (x, y, cut_w, _) = wide_cut(real.width, real.height, bounds.width, bounds.height);
        let scale = bounds.width / cut_w as f32;
        let whole = Rectangle { x: bounds.x - x as f32 * scale, y: bounds.y - y as f32 * scale, width: real.width as f32 * scale, height: real.height as f32 * scale };
        let picture = raster::Image { handle: self.handle.clone(), filter_method: raster::FilterMethod::Linear, rotation: Radians(0.0), border_radius: image_corners(self.corners), opacity: 1.0, snap: true };
        // The software renderer cuts a picture only by its layer, and a layer knows nothing of the page it lies in.
        iced::advanced::Renderer::with_layer(renderer, seen, |renderer| renderer.draw_image(picture, whole, bounds));
    }
}

/// An artist as a wide picture with the name on it.
pub(super) struct WidePicture<'a> {
    /// The artist's id in the library; none for a name the library does not have.
    pub id: Option<&'a str>,
    /// The artist's cover, as every list shows it.
    pub cover: Option<&'a str>,
    /// A larger picture that is already here, shown in its place.
    pub large: Option<Handle>,
    pub name: &'a str,
    /// The one line under the name.
    pub line: String,
    pub open: Message,
    /// Offer the pin while the pointer is on it.
    pub pin: bool,
    /// How much of the words is seen (0 to 1): they fade where a row is cut.
    pub words: f32,
}

/// A small card: a cover, a name and one line.
pub(super) struct SmallCard<'a> {
    pub cover: Option<&'a str>,
    pub title: &'a str,
    pub line: &'a str,
    /// What it stands for in the library (the Local label goes by it).
    pub id: &'a str,
    pub open: Message,
}

impl App {
    /// The room of a list as wide as the page's content.
    pub(super) fn page_room(&self) -> ListRoom {
        ListRoom::page(self.page_content_width())
    }

    /// What `wide_picture` shows, without its button: for a card that has more on it.
    pub(super) fn wide_face<'a>(&'a self, p: &WidePicture<'_>, size: Size, corners: iced::border::Radius) -> Element<'a, Message> {
        let Size { width: w, height: h } = size;
        let found = p.large.clone().or_else(|| p.cover.and_then(|c| self.covers.get(c)).cloned());
        let coming = p.cover.is_some_and(|c| self.cover_requested.contains(c) && !self.cover_failed.contains(c) && !self.artist_no_picture.contains(c));
        let bare = found.is_none();
        let art: Element<'a, Message> = match found {
            Some(handle) => Element::new(WideArt { handle, size, corners }),
            None if coming => shimmer::shimmer(w, h, self.motion && self.animations).corners(corners).into(),
            // The user icon in the part over the words.
            None => container(icon(ph::USER, icon_size::L).color(pal().text_secondary))
                .width(Length::Fixed(w))
                .height(Length::Fixed(h))
                .center_x(Length::Fixed(w))
                .padding(Padding { top: ((h - size::PICTURE_WORDS_H - icon_size::L) / 2.0).max(space::XS), ..Padding::ZERO })
                .style(move |_| container::Style { background: Some(Background::Color(pal().placeholder)), border: iced::Border { radius: corners, ..Default::default() }, ..Default::default() })
                .into(),
        };
        let pinnable = p.pin && p.id.is_some();
        let name_size = if w >= size::GRID_MIN_W { ty::SUBTITLE } else { ty::BODY };
        let room = w - 2.0 * space::S - if pinnable { size::TARGET } else { 0.0 };
        let line = |words: &str, px: f32, font: iced::Font| text(fit_measured(words, room, |t| drawn_width(t, px, font))).size(px).font(font).color(alpha(pal().text_primary, p.words)).wrapping(iced::widget::text::Wrapping::None);
        let words = container(clip::clip(column![line(p.name, name_size, title_font()), line(&p.line, ty::CAPTION, body_font())]))
            .width(Length::Fixed(w))
            .height(Length::Fixed(h))
            .align_y(iced::alignment::Vertical::Bottom)
            .padding(space::S);
        let mut layers = stack![art];
        if !bare {
            let veil = iced::widget::image(picture_veil(w, corners.bottom_left, self.screen_scale * self.scale()))
                .width(Length::Fixed(w))
                .height(Length::Fixed(size::PICTURE_VEIL_H))
                .content_fit(iced::ContentFit::Fill)
                .filter_method(iced::widget::image::FilterMethod::Nearest);
            layers = layers.push(container(veil).width(Length::Fixed(w)).height(Length::Fixed(h)).align_y(iced::alignment::Vertical::Bottom));
        }
        layers.push(words).into()
    }

    pub(super) fn wide_picture<'a>(&'a self, p: WidePicture<'_>, w: f32, h: f32, slides: Option<home::Carousel>) -> Element<'a, Message> {
        let radius = cover_radius(h);
        let id = p.id.unwrap_or_default();
        let pinnable = p.pin && p.id.is_some();
        let layers = self.wide_face(&p, Size::new(w, h), radius.into());
        let card: Element<'a, Message> = match slides {
            Some(row) => self.in_row(row, layers, p.open, radius),
            None => {
                let card = button(layers).padding(0.0).style(bare_tile_button(pal().text_primary, pal().text_primary, radius)).on_press(p.open);
                veil::veil(card, alpha(self.accent, tint::HOVER)).rounded(radius).into()
            }
        };
        let card = if self.labelled(id) { cornered_in(card, tip(word_tag(i18n::tr("LOCAL").to_string(), space::XXS), i18n::tr("On this computer")), Size::new(w, h)) } else { card };
        let card = if pinnable {
            let pinned = is_pinned(&self.pinned, sm::PinKind::Artist, id);
            let words = if pinned { i18n::tr("Unpin") } else { i18n::tr("Pin to the sidebar") };
            let pin = self.cover_action(ph::PUSH_PIN, pinned, words, Some(Message::TogglePin(sm::PinKind::Artist, id.to_string(), p.name.to_string())));
            let high = size::TARGET + space::XS;
            let foot = container(pin).width(Length::Fixed(w)).height(Length::Fixed(high)).align_x(Alignment::End).padding(Padding { right: space::XXS, bottom: space::XS, ..Padding::ZERO });
            motion::reveal::reveal_at_foot(card, Size::new(w, h), motion::reveal::Fade { picture: None, high }, foot)
        } else {
            card
        };
        tip(card, &i18n::trf("Open {}", &[p.name.to_string()]))
    }

    /// `face` in a row that slides: a press opens it, unless the pointer moves first and drags the row.
    fn in_row<'a>(&'a self, row: home::Carousel, face: Element<'a, Message>, open: Message, radius: f32) -> Element<'a, Message> {
        let wash = self.tile_wash(&open);
        mouse_area(veil::veil(face, wash).rounded(radius)).on_press(Message::CarouselPress(row, Box::new(open))).interaction(mouse::Interaction::Pointer).into()
    }

    /// A small card `w` wide. A press opens it; in a `slides` row it may also drag the row.
    pub(super) fn small_card<'a>(&'a self, card: SmallCard<'_>, w: f32, slides: Option<home::Carousel>) -> Element<'a, Message> {
        let SmallCard { cover, title, line, id, open } = card;
        let room = (w - 2.0 * space::XS - size::SONG_COVER - 2.0 * space::S).max(space::XXL);
        let shown = fit(title, room, ty::BODY);
        let labelled = self.labelled(id);
        let under = fit(line, room - if labelled { self.local_mark_w(false) } else { 0.0 }, ty::CAPTION);
        let second = row![text(under).size(ty::CAPTION).color(pal().text_secondary).wrapping(iced::widget::text::Wrapping::None)]
            .push(labelled.then(|| self.local_mark(false)))
            .spacing(space::XS)
            .align_y(Alignment::Center);
        let names = column![text(shown).size(ty::BODY).color(pal().text_primary).wrapping(iced::widget::text::Wrapping::None), second];
        let lead = vec![self.art(cover, size::SONG_COVER), container(clip::clip(names)).width(Length::Fixed(room)).into()];
        if let Some(slides) = slides {
            let face = container(row(lead).spacing(space::S).align_y(Alignment::Center)).width(Length::Fixed(w)).height(Length::Fixed(size::SONG_CARD_H)).align_y(Alignment::Center).padding([0.0, space::XS]).style(card_face(self.accent, None));
            return tip(self.in_row(slides, face.into(), open, cover_radius(size::SONG_CARD_H)), &i18n::trf("Open {}", &[title.to_string()]));
        }
        let card = SongCard {
            lead,
            lead_w: size::SONG_COVER + space::S + room,
            rest: Vec::new(),
            actions: None,
            actions_w: 0.0,
            words: i18n::trf("Open {}", &[title.to_string()]),
            play: open,
            wash: None,
            height: size::SONG_CARD_H,
        };
        container(self.song_card(card)).width(Length::Fixed(w)).into()
    }
}

/// `card` with a mark at its top right corner.
fn cornered_in<'a>(card: Element<'a, Message>, mark: Element<'a, Message>, size: Size) -> Element<'a, Message> {
    stack![card, container(mark).width(Length::Fixed(size.width)).height(Length::Fixed(size.height)).align_x(Alignment::End).padding(space::XS)].into()
}

/// Rows in one frame with hairlines between them, under a small title.
pub(super) fn boxed_group<'a>(title: Option<&str>, rows: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let mut inside = column![];
    for (i, row) in rows.into_iter().enumerate() {
        if i > 0 {
            inside = inside.push(hairline_h());
        }
        inside = inside.push(row);
    }
    let frame = container(inside).width(Length::Fill).padding(pal().frame).style(|_| container::Style {
        border: iced::Border { color: pal().border_line, width: pal().frame, radius: pal().soft.into() },
        ..Default::default()
    });
    column![].push(title.map(label)).push(frame).spacing(space::XS).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The software renderer does not cut a picture by itself.
    #[test]
    fn a_wide_picture_stays_inside_its_card_without_a_graphics_card() {
        use iced::advanced::renderer::Headless;
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let mut renderer = runtime.block_on(<Renderer as Headless>::new(iced::Font::DEFAULT, iced::Pixels(14.0), Some("tiny-skia"))).unwrap();
        let handle = Handle::from_rgba(40, 80, vec![255u8; 40 * 80 * 4]);
        let art = WideArt { handle, size: Size::new(40.0, 20.0), corners: 0.0.into() };
        let whole = Rectangle::with_size(Size::new(40.0, 100.0));
        let node = layout::Node::new(Size::new(40.0, 20.0)).move_to(iced::Point::new(0.0, 40.0));
        // Whole, and with its foot under the edge of a scrolling page.
        for seen in [100, 50] {
            iced::advanced::Renderer::reset(&mut renderer, whole);
            let viewport = Rectangle { height: seen as f32, ..whole };
            Widget::<(), Theme, Renderer>::draw(&art, &Tree::empty(), &mut renderer, &Theme::Dark, &renderer::Style { text_color: iced::Color::WHITE }, Layout::new(&node), mouse::Cursor::Unavailable, &viewport);
            let pixels = renderer.screenshot(Size::new(40, 100), 1.0, iced::Color::BLACK);
            let lit: Vec<usize> = (0..100).filter(|y| pixels[(y * 40 + 20) * 4] > 128).collect();
            assert_eq!(lit, (40..60.min(seen)).collect::<Vec<_>>());
        }
    }

    #[test]
    fn forms_at_their_limits() {
        for (w, form) in [(319.0, SongForm::Compact), (320.0, SongForm::Short), (559.0, SongForm::Short), (560.0, SongForm::Full)] {
            assert_eq!(ListRoom::column(w).form, form, "a column {w} wide");
        }
        // A page of its own keeps today's two forms.
        for (w, form) in [(439.0, SongForm::Compact), (440.0, SongForm::Full), (1600.0, SongForm::Full)] {
            assert_eq!(ListRoom::page(w).form, form, "a page {w} wide");
        }
    }

    #[test]
    fn a_short_card_keeps_its_number_and_length() {
        // The songs beside an album's cover at the starting window: a number, no cover.
        let room = ListRoom::column(414.0);
        let lead = size::INDEX_W + space::S;
        let (names, album) = room.widths(lead, 0.0);
        assert_eq!((names, album), (234.0, 0.0));
        let all = 2.0 * space::XS + lead + names + space::S + room.actions_w() + space::S + size::TIME_W;
        assert_eq!(all, 414.0, "nothing past the edge");
        // With a cover too the names keep some room at the narrowest.
        let (names, _) = ListRoom::column(size::SONG_SHORT_W).widths(lead + size::SONG_COVER + space::S, 0.0);
        assert!(names >= space::XXL, "{names}");
    }

    #[test]
    fn a_wide_cut_keeps_the_face_and_never_leaves_the_picture() {
        for (w, h) in [(600u32, 600u32), (539, 584), (1200, 400), (1, 1), (300, 900)] {
            for (bw, bh) in [(1060.0f32, 336.0f32), (240.0, 140.0), (141.0, 104.0)] {
                let (x, y, cw, ch) = wide_cut(w, h, bw, bh);
                assert!(cw >= 1 && ch >= 1 && x + cw <= w && y + ch <= h, "{w}x{h} into {bw}x{bh}: {x} {y} {cw} {ch}");
                // Not stretched: the cut has the box's shape, to a pixel.
                if w > 1 {
                    assert!((cw as f32 / ch as f32 - bw / bh).abs() <= 1.5 * bw / bh / ch.min(cw) as f32 + 0.01, "{w}x{h} into {bw}x{bh}: {cw}x{ch}");
                }
                assert!(y <= h / 6 + 1);
            }
        }
        // A square picture is cut a sixth of the way down, where a face is.
        assert_eq!(wide_cut(600, 600, 240.0, 140.0), (0, 100, 600, 350));
        // A picture wider than the box loses its sides evenly.
        let (x, y, cw, ch) = wide_cut(1200, 400, 240.0, 140.0);
        assert_eq!((y, ch), (0, 400));
        assert!((2 * x + cw).abs_diff(1200) <= 1);
    }

    #[test]
    fn words_on_a_picture_read_in_every_theme() {
        use crate::ui::palette::{self, contrast, Own, Style, WORDS_ON_FILL};
        // Where the words' two lines lie, from their feet to their tops.
        for style in Style::BUILT_IN {
            for light in [false, true] {
                let p = palette::of(style, light, &Own::default());
                let worst = if light { Color::BLACK } else { Color::WHITE };
                for gradients in [true, false] {
                    for up in 0..=(size::PICTURE_WORDS_H as usize) {
                        let ground = mix_colour(worst, p.bg_base, picture_veil_at(up as f32, gradients));
                        let c = contrast(p.text_primary, ground);
                        assert!(c >= WORDS_ON_FILL, "{style:?} light={light} gradients={gradients} {up} up: {c:.2}");
                    }
                }
            }
        }
    }

    #[test]
    fn columns_at_the_known_sizes() {
        assert_eq!([998.0, 678.0, 298.0, 100.0, 0.0].map(grid_columns), [4, 3, 2, 2, 2]);
    }
}
