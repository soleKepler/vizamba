use iced::border::Radius;
use iced::widget::{column, row, stack};

use super::*;
use crate::collection_view::{avoid_head_action, lines_of, Head, HeadAction, PageShape};
use crate::namebox::{cover_inks, still_box};

/// How an artist's page is laid out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum ArtistShape {
    /// The picture across the page, or its place while it is not known whether there is one, so the other shape never shows first.
    Wide,
    /// No picture large enough: the shape of an album page.
    Square,
}

/// How high the picture of a page is whose content is `content_w` wide, in a pane `pane_h` high: at most half of it, so the
/// music shows under it.
fn picture_high(content_w: f32, pane_h: f32) -> f32 {
    let by_width = match bp::of(content_w) {
        bp::Width::Wide => size::ARTIST_PICTURE_H,
        bp::Width::Regular => size::ARTIST_PICTURE_MID_H,
        bp::Width::Compact => size::ARTIST_PICTURE_LOW_H,
    };
    [size::ARTIST_PICTURE_H, size::ARTIST_PICTURE_MID_H].into_iter().find(|h| *h <= by_width && *h <= pane_h / 2.0).unwrap_or(size::ARTIST_PICTURE_LOW_H)
}

/// The room albums and songs have beside About; none where About comes after them.
fn list_beside_about(content_w: f32) -> Option<f32> {
    (content_w >= bp::WIDE_W).then_some(content_w - size::ARTIST_ABOUT_W - space::XL)
}

impl App {
    /// The shape of the open artist's page; none while another page is shown, or for someone the library does not have.
    pub(super) fn artist_shape(&self) -> Option<ArtistShape> {
        let page = self.artist_page.as_ref().filter(|p| !p.missing)?;
        if self.all_page.is_some() || self.album_page.is_some() || self.playlist_page.is_some() {
            return None;
        }
        let bare = self.backdrop_none.contains(&page.id) && self.backdrop_of(page).is_none();
        Some(if bare { ArtistShape::Square } else { ArtistShape::Wide })
    }

    fn backdrop_of(&self, page: &ArtistPage) -> Option<&Backdrop> {
        self.backdrop.as_ref().filter(|b| b.artist == page.id)
    }

    /// How high the picture across the open artist's page is.
    fn artist_picture_high(&self) -> f32 {
        picture_high(self.page_content_width(), self.middle_rect().map_or(self.window.height, |r| r.height))
    }

    /// The resting colour of what stands in the page's header: brighter while an artist's picture lies behind it.
    pub(super) fn header_ink(&self) -> Color {
        let over = self.artist_shape() == Some(ArtistShape::Wide) && self.page_scroll < self.artist_picture_high() && self.artist_page.as_ref().is_some_and(|p| self.backdrop_of(p).is_some());
        if over { pal().text_primary } else { pal().text_secondary }
    }

    /// The room for an artist's albums; none on another page, or where the row runs to the page's edge.
    pub(super) fn artist_list_width(&self) -> Option<f32> {
        match self.artist_shape()? {
            ArtistShape::Wide => list_beside_about(self.page_content_width()),
            ArtistShape::Square => matches!(self.collection_shape(), Some(PageShape::Columns { .. })).then(|| self.collection_room().w),
        }
    }

    /// The head of an artist's page. In a box as wide as the page (`wide`) the songs are counted there too; else under the box.
    pub(super) fn artist_head<'a>(&'a self, page: &'a ArtistPage, wide: bool) -> Head<'a> {
        let (albums, songs) = (count(page.albums.len(), "album"), count(page.songs.len(), "song"));
        let has_songs = !page.songs.is_empty();
        let cover = page.cover_art.as_deref();
        let generated = self.artist_image.as_ref().filter(|(id, _)| *id == page.id).map(|(_, h)| h);
        let mut actions = vec![HeadAction::new(Group::Play, ph::SHUFFLE, i18n::tr("Shuffle all songs"), has_songs.then_some(Message::ShuffleArtist))];
        if self.can_radio() && !vizamba_storage::is_local(&page.id) {
            let from = discover_view::RadioFrom { kind: vizamba_core::discover::Seed::Artist, id: page.id.clone(), name: page.name.clone(), seed: Vec::new() };
            actions.push(HeadAction::new(Group::Play, ph::RADIO, i18n::tr("Start radio"), Some(discover_view::radio_message(from))));
        }
        let pinned = is_pinned(&self.pinned, sm::PinKind::Artist, &page.id);
        let words = if pinned { i18n::tr("Unpin") } else { i18n::tr("Pin to the sidebar") };
        actions.push(HeadAction::new(Group::Library, ph::PUSH_PIN, words, Some(Message::TogglePin(sm::PinKind::Artist, page.id.clone(), page.name.clone()))).on(pinned));
        actions.push(avoid_head_action(avoid::Kind::Artist, page.id.clone(), page.name.clone(), self.avoided.has(avoid::Kind::Artist, &page.id)));
        let facts = songs.clone();
        Head {
            picture: Box::new(move |area, corners| match cover.and_then(|c| self.covers.get(c)).or(generated) {
                Some(h) => iced::widget::image(h.clone()).width(Length::Fixed(area.width)).height(Length::Fixed(area.height)).content_fit(iced::ContentFit::Cover).border_radius(image_corners(corners)).into(),
                None => self.placeholder_of(area, ph::USER, corners),
            }),
            name: &page.name,
            line: Box::new(move |room, ink| {
                let whole = format!("{albums} · {songs}");
                // Where both do not fit, the albums stay.
                let shown = if wide && drawn_width(&whole, ty::BODY, body_font()) <= room { whole } else { fit(&albums, room, ty::BODY) };
                text(shown).size(ty::BODY).color(ink).wrapping(iced::widget::text::Wrapping::None).into()
            }),
            inks: cover_inks(cover.and_then(|c| self.cover_accents.get(c)).copied().map(on_theme)),
            play: has_songs.then_some(Message::PlayArtistFrom(0)),
            play_words: i18n::tr("Play all songs"),
            actions,
            facts,
            under: None,
        }
    }

    /// The name box across the page: the name and the counts, then the actions with Play at the end.
    fn artist_box<'a>(&'a self, page: &'a ArtistPage) -> Element<'a, Message> {
        let mut head = self.artist_head(page, true);
        let content = self.page_content_width();
        let wide = bp::of(content) == bp::Width::Wide;
        // A narrow page keeps shuffle in the open; the three dots hold the rest.
        let open = if bp::of(content) == bp::Width::Compact { 1 } else { head.actions.len() };
        let targets = 1 + open + usize::from(open < head.actions.len());
        let buttons = targets as f32 * (size::TARGET + space::XS);
        let words = self.box_words(&head, (content - buttons).max(space::XXL), wide);
        let buttons = self.box_buttons(&mut head, open, false);
        // (Play's glyph ends on the page's right edge: its target reaches out by what is around the glyph.)
        let reach = (size::TARGET - icon_size::L) / 2.0;
        let inside = row![words, Space::new().width(Length::Fill), buttons].align_y(Alignment::Center);
        let inside = container(inside)
            .width(Length::Fixed(content + 2.0 * space::XL))
            .height(Length::Fixed(if wide { ui::theme::namebox::WIDE_H } else { ui::theme::namebox::STRIP_H }))
            .align_y(Alignment::Center)
            .padding(Padding { left: space::XL, right: space::XL - reach, ..Padding::ZERO });
        still_box(head.inks, Color::WHITE, Radius::default(), inside)
    }

    /// The box as the strip that stays under the page's header, and the height of the picture that must have gone before it.
    pub(super) fn artist_strip(&self) -> Option<(f32, Element<'_, Message>)> {
        let page = self.artist_page.as_ref().filter(|_| self.artist_shape() == Some(ArtistShape::Wide))?;
        Some((self.artist_picture_high(), self.artist_box(page)))
    }

    /// The picture across the open artist's page, from the page's top edge: clear, cut or fitted but never stretched, moving
    /// with the page as it is scrolled. A shade behind the header stays on the page's top edge.
    pub(super) fn artist_picture_layer(&self) -> Element<'_, Message> {
        let found = self.artist_page.as_ref().filter(|_| self.artist_shape().is_some()).and_then(|p| self.backdrop_of(p));
        let height = self.artist_picture_high();
        let Some(b) = found.filter(|_| self.page_scroll < height) else { return Space::new().into() };
        let width = self.page_width() - 2.0 * stroke::HAIRLINE; // inside the pane's border
        let filled = vizamba_core::pictures::across_fit(b.width, b.height, width, height, tint::BACKDROP_MOST).map(|cut| (width, cut));
        let (drawn, (x, y, w, h)) = filled.unwrap_or_else(|| vizamba_core::pictures::backdrop_fit(b.width, b.height, width, height, tint::BACKDROP_ZOOM));
        let picture = iced::widget::image(b.handle.clone()).crop(iced::Rectangle { x, y, width: w, height: h }).width(Length::Fixed(drawn)).height(Length::Fixed(height)).content_fit(iced::ContentFit::Fill);
        let mut layers = stack![Space::new().width(Length::Fill).height(Length::Fill)];
        if drawn < width {
            // Its own edge colours are carried on to the sides of the page.
            let flat = |colour: Color| container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| container::Style { background: Some(Background::Color(colour)), ..Default::default() });
            layers = layers.push(row![flat(b.sides.0), flat(b.sides.1)]);
        }
        layers = layers.push(container(picture).center_x(Length::Fill));
        if drawn < width {
            let fade = move |colour: Color, from: f32| {
                container(Space::new()).width(Length::Fixed(drawn * tint::BACKDROP_SIDE_FADE)).height(Length::Fill).style(move |_| container::Style {
                    background: Some(Background::Gradient(iced::gradient::Linear::new(iced::Radians(from)).add_stop(0.0, colour).add_stop(1.0, alpha(colour, 0.0)).into())),
                    ..Default::default()
                })
            };
            let quarter = std::f32::consts::FRAC_PI_2;
            let edges = row![fade(b.sides.0, quarter), Space::new().width(Length::Fill), fade(b.sides.1, 3.0 * quarter)].width(Length::Fixed(drawn));
            layers = layers.push(container(edges).center_x(Length::Fill));
        }
        let shade = alpha(pal().bg_base, tint::PICTURE_WORDS);
        let words = (space::L + size::BACK_BTN) / size::HEADER_SHADE_H;
        let shade = iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI)).add_stop(0.0, shade).add_stop(words, shade).add_stop(1.0, alpha(shade, 0.0));
        // (No lower than the picture itself reaches.)
        let shade_h = size::HEADER_SHADE_H.min(height - self.page_scroll);
        let shade = clip::clip(container(container(Space::new()).width(Length::Fill).height(Length::Fixed(size::HEADER_SHADE_H)).style(move |_| container::Style { background: Some(Background::Gradient(shade.into())), ..Default::default() })).max_height(shade_h));
        let under = container(layers.width(Length::Fill).height(Length::Fill)).width(Length::Fill).height(Length::Fixed(height)).clip(true);
        let moving = clip::clip(pin(under).y(-self.page_scroll).width(Length::Fill).height(Length::Fill));
        container(stack![moving, shade].width(Length::Fill).height(Length::Fill)).padding(stroke::HAIRLINE).width(Length::Fill).height(Length::Fill).into()
    }

    /// One artist: the head, then their albums as a row and their songs, with About beside or after them. A click on a song
    /// plays the artist's songs from there.
    pub(super) fn artist_page_view<'a>(&'a self, page: &'a ArtistPage) -> Element<'a, Message> {
        if page.missing {
            let words = column![
                self.hero_name(&page.name),
                text(i18n::tr("This artist isn't in your library yet.")).size(ty::BODY).color(pal().text_secondary),
            ]
            .spacing(space::XS);
            // On a narrow page the name stands under the picture.
            return side_margins(if bp::of(self.page_content_width()) == bp::Width::Compact {
                column![self.placeholder_cover(size::PAGE_COVER_COMPACT, ph::USER), words].spacing(space::S).into()
            } else {
                row![self.placeholder_cover(size::ALBUM_PAGE_COVER, ph::USER), words].spacing(space::L).into()
            });
        }
        let content = self.page_content_width();
        if self.artist_shape() != Some(ArtistShape::Square) {
            // The picture itself lies behind the page (`artist_picture_layer`), from above the header to the box.
            let room = Space::new().height(Length::Fixed(self.artist_picture_high() - size::PAGE_HEADER_H - space::XS));
            let body = match list_beside_about(content) {
                Some(w) => side_margins(row![container(self.artist_music(page, ListRoom::column(w), true)).width(Length::Fixed(w)), self.artist_about(page, size::ARTIST_ABOUT_W)].spacing(space::XL).into()),
                None => column![self.artist_music(page, self.page_room(), false), side_margins(self.artist_about(page, content))].spacing(space::XL).into(),
            };
            return column![column![room, self.artist_box(page)], body].spacing(space::L).into();
        }
        match self.collection_shape() {
            // The head stands beside the scroll (`page_beside`).
            Some(PageShape::Columns { gap, about_below, .. }) => {
                let room = self.collection_room();
                let about = about_below.then(|| self.artist_about(page, room.w));
                self.beside_head(column![self.artist_music(page, room, true)].push(about).spacing(space::XL).into(), gap)
            }
            _ => column![side_margins(self.collection_card(self.artist_head(page, false))), self.artist_music(page, self.page_room(), false), side_margins(self.artist_about(page, content))].spacing(space::L).into(),
        }
    }

    /// The artist's albums and songs. `inset`: they already stand in a column of their own; else the albums' row runs to the
    /// page's edge and the rest keeps the page's margins.
    fn artist_music<'a>(&'a self, page: &'a ArtistPage, room: ListRoom, inset: bool) -> Element<'a, Message> {
        let margins = |e: Element<'a, Message>| if inset { e } else { side_margins(e) };
        let accent = self.accent;
        let mut sections = column![].spacing(space::XL);
        if !page.albums.is_empty() {
            let c = home::Carousel::ArtistAlbums;
            let items: Vec<CarouselItem> = page
                .albums
                .iter()
                .map(|a| CarouselItem {
                    snippet: None,
                    title: a.name.clone(),
                    subtitle: a.year.map(|y| y.to_string()).unwrap_or_default(),
                    cover: a.cover_art.clone(),
                    fallback: None,
                    playlist: None,
                    open: Message::OpenAlbumPage(a.id.clone()),
                })
                .collect();
            let sel = self.carousel_sel[c.index()];
            let arrows = row![
                self.header_action(ph::caret_start(), i18n::tr("Previous"), (sel > 0).then_some(Message::CarouselStep(c, -1))),
                self.header_action(ph::caret_end(), i18n::tr("Next"), (sel < self.carousel_max_sel(c)).then_some(Message::CarouselStep(c, 1))),
            ]
            .spacing(space::XS);
            let toggle = text_button(i18n::tr("SHOW ALL"), accent, false).on_press(Message::OpenAll(AllKind::ArtistAlbums));
            let head = if bp::of(room.w) == bp::Width::Compact {
                row![container(label(i18n::tr("Albums"))).width(Length::Fill), toggle]
            } else {
                row![label(i18n::tr("Albums")), Space::new().width(Length::Fill), arrows, toggle]
            }
            .spacing(space::S)
            .align_y(Alignment::Center);
            let body: Element<'a, Message> = self.carousel_bleed(c, items);
            sections = sections.push(column![margins(head.into()), if inset { body } else { left_margin(body) }].spacing(space::M));
        }
        if !page.songs.is_empty() {
            let mut list = self.artist_songs_list(page, page.shown, room);
            if page.shown < page.songs.len() {
                list = list.push(
                    container(
                        text_button(i18n::trf("SHOW ALL ({} of {})", &[i18n::number(page.shown as u64), i18n::number(page.songs.len() as u64)]), accent, false)
                            .on_press(Message::OpenAll(AllKind::ArtistSongs)),
                    )
                    .padding([space::M, space::S]),
                );
            }
            sections = sections.push(margins(column![label(i18n::tr("Songs")), list].spacing(space::S).into()));
        } else if page.albums.is_empty() {
            sections = sections.push(self.empty_state(ph::VINYL_RECORD, i18n::tr("Nothing here yet"), i18n::tr("Nothing of this artist is in the local library yet."), self.sync_way()));
        }
        sections.into()
    }

    /// How high About is likely to be at this width, so a column can tell whether it has room for it.
    pub(super) fn artist_about_height(&self, page: &ArtistPage, w: f32) -> f32 {
        let room = (w - 2.0 * space::S).max(space::XXL);
        let title = size::CAPTION_LINE_H + space::XS + 2.0 * space::S;
        match self.artist_info.as_ref().filter(|(id, _)| *id == page.id) {
            Some((_, info)) => title + paragraphs(&info.text).map(|p| lines_of(p, ty::BODY, room) as f32 * size::BOX_LINE_H + space::S).sum::<f32>() + size::TARGET,
            None => title + lines_of(i18n::tr(NO_BIOGRAPHY), ty::BODY, room) as f32 * size::BOX_LINE_H + 2.0 * (space::S + size::TARGET),
        }
    }

    /// About the artist, in a card `w` wide: the biography saved here with where it came from, or how to get one.
    pub(super) fn artist_about(&self, page: &ArtistPage, w: f32) -> Element<'_, Message> {
        let fetching = self.artist_fetching.as_deref() == Some(page.id.as_str());
        let want = self.online_wanted();
        let words = |s: String| text(s).size(ty::BODY).color(pal().text_secondary).line_height(iced::widget::text::LineHeight::Absolute(size::BOX_LINE_H.into())).wrapping(iced::widget::text::Wrapping::WordOrGlyph);
        let mut body = column![].spacing(space::S).width(Length::Fill);
        if let Some((_, info)) = self.artist_info.as_ref().filter(|(id, _)| *id == page.id) {
            for p in paragraphs(&info.text) {
                body = body.push(words(p.to_string()));
            }
            let room = (w - 2.0 * space::S - 2.0 * size::TARGET - 2.0 * space::XS).max(space::XXL);
            let caption = |s: String| -> Element<'_, Message> {
                let shown = fit(&s, room, ty::CAPTION);
                cut_tip(&s, &shown, text(shown.clone()).size(ty::CAPTION).color(pal().text_secondary).wrapping(iced::widget::text::Wrapping::None))
            };
            let source: Element<'_, Message> = if info.edited {
                caption(i18n::tr("Edited by you").to_string())
            } else if info.source_title.is_empty() || info.source_url.is_empty() {
                caption(online::source_words(&info.source))
            } else {
                // The colon leads to the link.
                let link = self.text_link(fit(&info.source_title, room, ty::CAPTION), ty::CAPTION, false, pal().text_secondary, Message::OpenUrl(info.source_url.clone()));
                column![caption(format!("{}:", online::source_words(&info.source))), link].into()
            };
            let mut foot = row![container(source).width(Length::Fill)].spacing(space::XS).align_y(Alignment::Center);
            if fetching {
                foot = foot.push(text(i18n::tr("Looking…")).size(ty::CAPTION).color(pal().text_secondary));
            } else if want.any() {
                foot = foot.push(self.title_action(ph::ARROW_CLOCKWISE, false, i18n::tr("Get the biography again"), Some(Message::GenerateArtistInfo)));
            }
            foot = foot.push(self.title_action(ph::NOTE_PENCIL, false, i18n::tr("Edit the biography"), Some(Message::EditArtistInfo)));
            body = body.push(foot);
        } else {
            let to_settings = |words: &str| self.text_link(words.to_string(), ty::BODY, false, self.accent, Message::OpenOnlineSettings);
            body = body.push(words(i18n::tr(NO_BIOGRAPHY).to_string()));
            body = if fetching {
                body.push(words(i18n::tr("Looking…").to_string()))
            } else if want.server && !want.wikipedia && !want.audiodb && self.artist_auto_tried.contains(&page.id) {
                body.push(words(i18n::tr("Your server has no biography for this artist.").to_string())).push(to_settings(i18n::tr("Get one from Wikipedia: Settings > Online")))
            } else if want.any() {
                let mut names: Vec<&str> = Vec::new();
                if want.server {
                    names.push(i18n::tr("your server"));
                }
                if want.wikipedia {
                    names.push(i18n::tr("MusicBrainz, Wikidata and Wikipedia"));
                }
                if want.audiodb {
                    names.push(i18n::tr("TheAudioDB"));
                }
                let get = text_button(if want.server || want.wikipedia { i18n::tr("GET THE BIOGRAPHY") } else { i18n::tr("GET A PICTURE") }, self.accent, false).on_press(Message::GenerateArtistInfo);
                let names = names.iter().map(|n| n.to_string()).reduce(|all, next| i18n::trf("{} and {}", &[all, next])).unwrap_or_default();
                body.push(tip(get, &i18n::trf("Sends the artist's name (and its MusicBrainz id, if the server has one) to {}", &[names])))
            } else if self.on_local_artist() {
                // The server's switch does not count for someone the server does not have.
                body.push(to_settings(i18n::tr("Get one from Wikipedia: Settings > Online")))
            } else {
                body.push(words(i18n::tr("Biographies are switched off.").to_string())).push(to_settings(i18n::tr("Settings > Online")))
            };
        }
        let card = container(body).width(Length::Fixed(w)).padding(space::S).style(card_face(self.accent, None));
        column![label(i18n::tr("About")), card].spacing(space::XS).into()
    }
}

const NO_BIOGRAPHY: &str = "There is no biography for this artist yet.";

fn paragraphs(words: &str) -> impl Iterator<Item = &str> {
    words.split("\n\n").map(str::trim).filter(|p| !p.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_artist_picture_has_three_heights() {
        assert_eq!(picture_high(998.0, 864.0), 336.0);
        assert_eq!(picture_high(678.0, 664.0), 240.0);
        assert_eq!(picture_high(298.0, 424.0), 176.0);
        // On a low page the music still shows.
        assert_eq!(picture_high(998.0, 560.0), 240.0);
        assert_eq!(picture_high(998.0, 424.0), 176.0);
    }

    #[test]
    fn about_stands_beside_the_songs_from_wide_on() {
        assert_eq!(list_beside_about(998.0), Some(998.0 - 280.0 - 32.0));
        assert_eq!(list_beside_about(720.0), Some(408.0));
        assert_eq!(list_beside_about(678.0), None);
    }
}
