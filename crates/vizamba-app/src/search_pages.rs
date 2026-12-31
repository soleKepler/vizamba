//! Search and its results.

use iced::widget::column;

use vizamba_storage::model::Artist;
use vizamba_storage::textmatch::fold;

use super::*;
use crate::collection_view::{page_shape, Head, HeadAction, PageShape};
use crate::namebox::cover_inks;

/// The one result a search shows large.
#[derive(Debug, Clone, Copy)]
pub enum Best<'a> {
    Artist(&'a Artist),
    Album(&'a Album),
    Song(&'a Song),
}

/// What a search most likely meant: the name that is the search itself, else one that starts with it, else one with a word
/// that starts with it. Between equals an artist, then an album, then a song, each in the search's own order.
pub fn best_match<'a>(r: &'a SearchResult, query: &str) -> Option<Best<'a>> {
    let q = fold(query.trim());
    if q.is_empty() {
        return None;
    }
    let rank = |name: &str| {
        let name = fold(name);
        let word = || name.match_indices(&q).any(|(at, _)| !name[..at].ends_with(char::is_alphanumeric));
        if name == q { Some(0) } else if name.starts_with(&q) { Some(1) } else if word() { Some(2) } else { None }
    };
    // (Asked for on every drawing of the page: only the first of each kind, however many a SHOW ALL page has left here.)
    let artists = r.artists.iter().take(SEARCH_FIRST).map(|a| (rank(&a.name), Best::Artist(a)));
    let albums = r.albums.iter().take(SEARCH_FIRST).map(|a| (rank(&a.name), Best::Album(a)));
    let songs = r.songs.iter().take(SEARCH_FIRST).map(|s| (rank(&s.title), Best::Song(s)));
    artists.chain(albums).chain(songs).filter_map(|(rank, b)| Some((rank?, b))).min_by_key(|(rank, _)| *rank).map(|(_, b)| b)
}

impl Best<'_> {
    /// The other results: artists, albums and songs.
    fn rest_of<'r>(&self, r: &'r SearchResult) -> (Vec<&'r Artist>, Vec<&'r Album>, Vec<&'r Song>) {
        let id = match self {
            Best::Artist(a) => &a.id,
            Best::Album(a) => &a.id,
            Best::Song(s) => &s.id,
        };
        let (artist, album, song) = (matches!(self, Best::Artist(_)), matches!(self, Best::Album(_)), matches!(self, Best::Song(_)));
        (
            r.artists.iter().filter(|a| !artist || a.id != *id).collect(),
            r.albums.iter().filter(|a| !album || a.id != *id).collect(),
            r.songs.iter().filter(|s| !song || s.id != *id).collect(),
        )
    }
}

/// What Play or Shuffle of an artist in the search does; nothing when the library has no song of theirs.
fn artist_play(lib: Option<&LibrarySnapshot>, id: &str, name: &str, shuffled: bool) -> Option<Message> {
    let lib = lib?;
    let any = lib.albums_of_artist(id).iter().any(|a| lib.album_detail(&a.id).is_some_and(|d| !d.songs.is_empty()));
    any.then(|| Message::GroupPlay(GroupKind::Artist, id.to_string(), name.to_string(), shuffled))
}

impl App {
    /// The search results without what the avoid list hides, and how many that was.
    pub(super) fn search_filtered(&self) -> Option<(std::borrow::Cow<'_, SearchResult>, usize)> {
        let res = self.search_results.as_ref()?;
        if self.avoid_search && !self.avoided.is_empty() {
            let hidden = SearchResult {
                artists: res.artists.iter().filter(|a| !self.avoided.artist(&a.id)).cloned().collect(),
                albums: res.albums.iter().filter(|a| !self.avoided.album(a)).cloned().collect(),
                songs: res.songs.iter().filter(|s| !self.avoided.song(s)).cloned().collect(),
            };
            let n = res.artists.len() + res.albums.len() + res.songs.len() - hidden.artists.len() - hidden.albums.len() - hidden.songs.len();
            Some((std::borrow::Cow::Owned(hidden), n))
        } else {
            // (Asked for on every redraw of the search page: the results are lent, not copied.)
            Some((std::borrow::Cow::Borrowed(res), 0))
        }
    }

    /// The best match as the head of a page, and what a press beside its buttons does. (It is taken from the results the
    /// app holds, which outlive what is worked out for one drawing.)
    fn best_head(&self, best: &Best<'_>) -> Option<(Head<'_>, Message)> {
        let found = self.search_results.as_ref()?;
        let colour = |cover: Option<&str>| cover_inks(cover.and_then(|c| self.cover_accents.get(c)).copied().map(on_theme));
        Some(match best {
            Best::Album(b) => {
                let a = found.albums.iter().find(|a| a.id == b.id)?;
                let cover = a.cover_art.as_deref();
                let actions = collection_view::AlbumState {
                    id: &a.id,
                    name: &a.name,
                    radio: None,
                    server: self.server.is_some(),
                    kept: self.offline_state(&a.id),
                    pinned: is_pinned(&self.pinned, sm::PinKind::Album, &a.id),
                    avoided: self.avoided.has(avoid::Kind::Album, &a.id),
                };
                let head = Head {
                    picture: Box::new(move |size, corners| self.marked_cover(self.picture_cut(cover, size, corners), size.width, &a.id)),
                    name: &a.name,
                    line: Box::new(move |room, ink| self.artist_links_on(&self.album_credits(a), ty::BODY, room, ink)),
                    inks: colour(cover),
                    play: Some(Message::OpenAlbum(a.id.clone())),
                    play_words: i18n::tr("Play album"),
                    actions: collection_view::album_actions(actions),
                    facts: String::new(),
                    under: None,
                };
                (head, Message::OpenAlbumPage(a.id.clone()))
            }
            Best::Artist(b) => {
                let a = found.artists.iter().find(|a| a.id == b.id)?;
                let cover = a.cover_art.as_deref();
                let albums = a.album_count.map(|n| count(n as usize, "album")).unwrap_or_default();
                let head = Head {
                    picture: Box::new(move |size, corners| {
                        let picture = match cover.filter(|c| self.covers.contains_key(*c)) {
                            Some(_) => self.picture_cut(cover, size, corners),
                            None => self.placeholder_of(size, ph::USER, corners),
                        };
                        self.marked_cover(picture, size.width, &a.id)
                    }),
                    name: &a.name,
                    line: Box::new(move |room, ink| text(fit(&albums, room, ty::BODY)).size(ty::BODY).color(ink).wrapping(iced::widget::text::Wrapping::None).into()),
                    inks: colour(cover),
                    play: artist_play(self.library.as_deref(), &a.id, &a.name, false),
                    play_words: i18n::tr("Play all songs"),
                    actions: vec![HeadAction::new(menu::Group::Play, ph::SHUFFLE, i18n::tr("Shuffle all songs"), artist_play(self.library.as_deref(), &a.id, &a.name, true))],
                    facts: String::new(),
                    under: None,
                };
                (head, Message::ShowArtist(a.id.clone(), a.name.clone()))
            }
            Best::Song(b) => {
                let s = found.songs.iter().find(|s| s.id == b.id)?;
                let cover = s.cover_art.as_deref();
                let play = Message::PlaySong(Box::new(s.clone()));
                let head = Head {
                    picture: Box::new(move |size, corners| self.marked_cover(self.picture_cut(cover, size, corners), size.width, &s.id)),
                    name: &s.title,
                    line: Box::new(move |room, ink| self.artist_links_on(&self.song_credits(s), ty::BODY, room, ink)),
                    inks: colour(cover),
                    play: Some(play.clone()),
                    play_words: i18n::tr("Play"),
                    actions: vec![HeadAction::new(menu::Group::Play, ph::DOTS_THREE, i18n::tr("Song menu"), Some(Message::SongMenu(SongRef::Plain(Box::new(s.clone())))))],
                    facts: String::new(),
                    under: None,
                };
                (head, play)
            }
        })
    }

    /// The Lyrics cards of the current search as carousel items.
    pub(super) fn lyric_items(&self) -> Vec<CarouselItem> {
        self.lyric_cards
            .iter()
            .map(|card| CarouselItem {
                snippet: Some(card.snippet.clone()),
                title: card.song.title.clone(),
                subtitle: card.song.artist.clone().unwrap_or_default(),
                cover: card.song.cover_art.clone(),
                fallback: None,
                playlist: None,
                open: Message::PlayLyricHit(Box::new(card.song.clone()), card.start_ms),
            })
            .collect()
    }

    pub(super) fn show_all_button(&self, kind: AllKind) -> Element<'_, Message> {
        text_button(i18n::tr("SHOW ALL"), self.accent, false).on_press(Message::OpenAll(kind)).into()
    }

    pub(super) fn search_page(&self) -> Element<'_, Message> {
        let q = self.search.trim();
        let Some((res, hidden_n)) = self.search_filtered() else {
            return text(i18n::trf("Searching for “{}”…", &[(q).to_string()])).size(ty::BODY).color(pal().text_secondary).into();
        };
        let note = self.avoid_search_note(hidden_n);
        if res.artists.is_empty() && res.albums.is_empty() && res.songs.is_empty() && self.lyric_cards.is_empty() {
            let line = i18n::trf("Nothing found for “{}”.", &[(q).to_string()]);
            let clear = self.empty_way(&i18n::upper(i18n::tr("Clear search")), Message::SearchInput(String::new()));
            return column![self.empty_state(ph::MAGNIFYING_GLASS, i18n::tr("No matches"), &line, clear), note].spacing(space::M).into();
        }
        let content = self.page_content_width();
        let best = best_match(&res, q);
        // What the box shows is not said again in the lists beside and under it.
        let (artists, albums, songs) = best.map_or_else(|| (res.artists.iter().collect(), res.albums.iter().collect(), res.songs.iter().collect()), |b| b.rest_of(&res));
        let head = |title: &str, more: Option<AllKind>| -> Element<'_, Message> {
            // As high as its button, so headings side by side stand on one line with or without one.
            row![label(title), Space::new().width(Length::Fill)].push(more.map(|kind| self.show_all_button(kind))).height(Length::Fixed(size::TARGET)).align_y(Alignment::Center).into()
        };
        let artist_list = |w: Option<f32>, most: usize| -> Element<'_, Message> {
            let shown: Vec<Artist> = artists.iter().take(most).map(|a| (*a).clone()).collect();
            let list = match w {
                Some(w) => column(shown.iter().map(|a| self.artist_card(a, w))).spacing(space::M).into(),
                None => self.artist_grid(&shown),
            };
            column![head(i18n::tr("Artists"), (artists.len() > most).then_some(AllKind::SearchArtists)), list].spacing(space::S).into()
        };
        let album_list = |w: f32| -> Element<'_, Message> {
            let shown: Vec<Album> = albums.iter().take(Self::SEARCH_SECTION_ROWS).map(|a| (*a).clone()).collect();
            column![head(i18n::tr("Albums"), (albums.len() > shown.len()).then_some(AllKind::SearchAlbums)), self.album_grid_in(&shown, w)].spacing(space::S).into()
        };
        let song_list = |room: ListRoom, most: usize| -> Element<'_, Message> {
            column![head(i18n::tr("Songs"), (songs.len() > most).then_some(AllKind::SearchSongs)), self.song_rows(songs.iter().take(most).copied(), room)].spacing(space::S).into()
        };
        let mut col = column![].spacing(space::L);
        let rows = 2 * grid_columns(content);
        match best.and_then(|b| self.best_head(&b)).map(|(h, open)| (h, open, page_shape(content, f32::INFINITY, 0.0))) {
            Some((h, open, shape)) => {
                let menu = match best {
                    Some(Best::Song(s)) => Some(Message::SongMenu(SongRef::Plain(Box::new(s.clone())))),
                    _ => None,
                };
                let words = if menu.is_some() { i18n::trf("Play “{}”", &[h.name.to_string()]) } else { i18n::trf("Open {}", &[h.name.to_string()]) };
                let (picture, high) = match shape {
                    PageShape::Columns { cover, .. } => (self.hung_box(&h, cover), cover),
                    PageShape::Card => (self.collection_card(h), size::COLLECTION_CARD_H),
                };
                let radius = cover_radius(high);
                let veiled = veil::veil(picture, alpha(self.accent, tint::HOVER)).rounded(radius);
                // (opened when it is let go, so a song can be dragged to a playlist from here as from its row)
                let pressed = button(veiled).padding(0.0).style(bare_tile_button(pal().text_primary, pal().text_primary, radius)).on_press(open);
                let mut pressed = mouse_area(pressed);
                if let Some(menu) = menu {
                    pressed = pressed.on_right_press(menu);
                }
                if let Some(Best::Song(s)) = best {
                    pressed = pressed.on_enter(Message::HoverSong(Some(s.id.clone()))).on_exit(Message::HoverSongOff(s.id.clone()));
                }
                let best = column![head(i18n::tr("Best match"), None), tip(pressed, &words)].spacing(space::S);
                match shape {
                    PageShape::Columns { cover, gap, .. } => {
                        let w = content - cover - gap;
                        // As many songs as stand beside the box.
                        let beside = ((cover + ui::theme::namebox::HANG_H + space::XS) / (size::SONG_CARD_H + space::XS)) as usize;
                        let list = if !songs.is_empty() {
                            Some(song_list(ListRoom::column(w), beside))
                        } else if !albums.is_empty() {
                            Some(album_list(w))
                        } else {
                            None
                        };
                        col = col.push(row![best.width(Length::Fixed(cover))].push(list).spacing(gap));
                        let left = !albums.is_empty() && !songs.is_empty();
                        if !artists.is_empty() && left {
                            // As many pictures as the albums beside them are high.
                            let (cols, tile, _) = tile_layout(w);
                            let lines = albums.len().min(Self::SEARCH_SECTION_ROWS).div_ceil(cols) as f32;
                            let most = ((lines * (tile + size::TILE_WORDS_H + space::L)) / (size::ARTIST_WIDE_H + space::M)) as usize;
                            col = col.push(row![container(artist_list(Some(cover), most.max(1))).width(Length::Fixed(cover)), container(album_list(w)).width(Length::Fixed(w))].spacing(gap));
                        } else if !artists.is_empty() {
                            col = col.push(artist_list(None, rows));
                        } else if left {
                            col = col.push(album_list(content));
                        }
                    }
                    PageShape::Card => {
                        col = col.push(best);
                        if !songs.is_empty() {
                            col = col.push(song_list(self.page_room(), Self::SEARCH_SECTION_ROWS));
                        }
                        if !artists.is_empty() {
                            col = col.push(artist_list(None, rows));
                        }
                        if !albums.is_empty() {
                            col = col.push(album_list(content));
                        }
                    }
                }
            }
            None => {
                if !artists.is_empty() {
                    col = col.push(artist_list(None, rows));
                }
                if !albums.is_empty() {
                    col = col.push(album_list(content));
                }
                if !songs.is_empty() {
                    col = col.push(song_list(self.page_room(), Self::SEARCH_SECTION_ROWS));
                }
            }
        }
        if !self.lyric_cards.is_empty() {
            let c = home::Carousel::Lyrics;
            let sel = self.carousel_sel[c.index()];
            let arrows = row![
                self.header_action(ph::caret_start(), i18n::tr("Previous"), (sel > 0).then_some(Message::CarouselStep(c, -1))),
                self.header_action(ph::caret_end(), i18n::tr("Next"), (sel < self.carousel_max_sel(c)).then_some(Message::CarouselStep(c, 1))),
            ]
            .spacing(space::XS);
            col = col.push(column![
                row![label(i18n::tr("Lyrics")), Space::new().width(Length::Fill), arrows, self.show_all_button(AllKind::SearchLyrics)].spacing(space::S).align_y(Alignment::Center),
                Space::new().height(Length::Fixed(space::M)),
                self.carousel_view(c, self.lyric_items())
            ]);
        }
        // While the lyrics are still being gathered, a search can miss songs: say so.
        let songs_total = self.library.as_ref().map_or(0, |l| server_songs(l) as usize);
        let looked = self.lyrics_known.len().min(songs_total);
        if self.server.is_some() && songs_total > 0 && looked < songs_total {
            col = col.push(text(i18n::trf("Lyrics are still being gathered: {} of {} songs looked at so far.", &[i18n::number(looked as u64), i18n::number(songs_total as u64)])).size(ty::CAPTION).color(pal().text_secondary));
        }
        col.push(note).into()
    }

    /// A whole list on a page of its own (SHOW ALL): everything in it at once, below the page's title and back arrow.
    pub(super) fn all_page_view(&self, kind: AllKind) -> Element<'_, Message> {
        match kind {
            AllKind::SearchArtists | AllKind::SearchAlbums | AllKind::SearchSongs => self.found_page(kind),
            AllKind::SearchLyrics => self.lyric_grid(),
            AllKind::RecentAlbums => {
                let live = if self.recent_all.is_empty() { &self.albums } else { &self.recent_all };
                let albums: Vec<Album> = home::mix_recent(live, &self.newest_added, &self.home_data.recent_albums, &self.avoided, home::RECENT_ALBUMS).into_iter().cloned().collect();
                self.album_grid(&albums)
            }
            AllKind::ArtistAlbums => self.artist_page.as_ref().map_or_else(|| Space::new().into(), |a| self.album_grid(&a.albums)),
            AllKind::ArtistSongs => self.artist_page.as_ref().map_or_else(|| Space::new().into(), |a| self.artist_songs_list(a, usize::MAX, self.page_room()).into()),
        }
    }

    /// A search's SHOW ALL page: every match, shown in pieces like the library's long lists. Only what is shown is
    /// copied out of the results, which may be the whole library.
    fn found_page(&self, kind: AllKind) -> Element<'_, Message> {
        let Some(res) = &self.search_results else { return Space::new().into() };
        let hide = self.avoid_search && !self.avoided.is_empty();
        let most = self.found_shown;
        let (list, shown, total) = match kind {
            AllKind::SearchArtists => {
                let (some, total) = first_shown(&res.artists, most, |a| hide && self.avoided.artist(&a.id));
                (self.artist_grid(&some), some.len(), total)
            }
            AllKind::SearchAlbums => {
                let (some, total) = first_shown(&res.albums, most, |a| hide && self.avoided.album(a));
                (self.album_grid(&some), some.len(), total)
            }
            _ => {
                let (some, total) = first_shown(&res.songs, most, |s| hide && self.avoided.song(s));
                (Element::from(self.song_rows(some.iter(), self.page_room())), some.len(), total)
            }
        };
        column![list, self.show_more(shown, total, Message::MoreFound)].into()
    }

    /// All the lyrics cards in rows, as many to a row as fit.
    pub(super) fn lyric_grid(&self) -> Element<'_, Message> {
        let gap = space::M;
        let avail = self.page_content_width();
        let cols = (((avail + gap) / (size::LYRIC_CARD_W + gap)).floor() as usize).max(1);
        // The cards share the whole width between them.
        let w = ((avail - gap * (cols - 1) as f32) / cols as f32).max(size::LYRIC_CARD_W.min(avail));
        let band_h = w + size::LYRIC_CARD_TEXT_H;
        let items = self.lyric_items();
        let mut grid = column![].spacing(gap);
        for chunk in items.chunks(cols) {
            let mut line = row![].spacing(gap);
            for item in chunk {
                let picture = self.art(item.cover.as_deref(), w);
                let card = self.lyric_card(item, picture, w, band_h, 1.0);
                let card = veil::veil(card, alpha(self.accent, tint::HOVER)).rounded(cover_radius(w));
                line = line.push(mouse_area(tip(card, i18n::tr("Play from the matching line"))).on_press(item.open.clone()).interaction(mouse::Interaction::Pointer));
            }
            // A lone tile (a narrow page) sits in the middle, not at the left edge.
            grid = grid.push(if cols == 1 { Element::from(container(line).width(Length::Fill).center_x(Length::Fill)) } else { line.into() });
        }
        grid.into()
    }

    /// One lyrics card: the cover, the song and the lines around the match with the match in the accent.
    /// (`words`: how much of the card's words show, less than 1 where the end of its row cuts the card.)
    pub(super) fn lyric_card<'a>(&'a self, item: &CarouselItem, picture: Element<'a, Message>, w: f32, band_h: f32, words: f32) -> Element<'a, Message> {
        let Some(sn) = &item.snippet else { return Space::new().into() };
        let (title, artist) = (fit(&item.title, w - 2.0 * space::S, ty::BODY), fit(&item.subtitle, w - 2.0 * space::S, ty::CAPTION));
        // A song with the search more than once says how many times, in a tag on its cover.
        let picture: Element<'a, Message> = if sn.matches > 1 && words >= 1.0 {
            cornered(picture, word_tag(i18n::trf("{} matches", &[sn.matches.to_string()]), space::XXS).into(), w)
        } else {
            picture
        };
        let text_part = container(
            column![
                text(title).size(ty::BODY).wrapping(iced::widget::text::Wrapping::None),
                text(artist).size(ty::CAPTION).color(pal().text_secondary).wrapping(iced::widget::text::Wrapping::None),
                Space::new().height(Length::Fixed(space::XS)),
                self.snippet_box(sn, w - 2.0 * space::S),
            ]
            .spacing(space::XXS),
        )
        .padding(space::S)
        .width(Length::Fixed(w));
        // On a card the row's edge cuts, the words go under the card's own colour, so no letter is cut in two.
        let text_part: Element<'a, Message> = if words < 1.0 {
            let over = container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| container::Style { background: Some(Background::Color(alpha(pal().bg_raised, 1.0 - words))), ..Default::default() });
            stack![text_part, container(over).padding(stroke::HAIRLINE)].into()
        } else {
            text_part.into()
        };
        container(column![picture, text_part].width(Length::Fixed(w)))
            .height(Length::Fixed(band_h))
            .style(move |_| container::Style { background: Some(Background::Color(pal().bg_raised)), border: iced::Border { color: pal().border_line, width: stroke::HAIRLINE, radius: cover_radius(w).into() }, ..Default::default() })
            .into()
    }

    pub(super) fn avoid_search_note(&self, hidden: usize) -> Element<'_, Message> {
        if hidden == 0 || !self.avoid_search_note {
            return Space::new().into();
        }
        row![
            text(if hidden == 1 {
                i18n::tr("1 result left out because you avoid it. You can also check the avoided list:").to_string()
            } else {
                i18n::trf("{} results left out because you avoid them. You can also check the avoided list:", &[i18n::number(hidden as u64)])
            })
            .size(ty::CAPTION)
            .color(pal().text_secondary),
            self.text_link(i18n::tr("Settings > Avoided").to_string(), ty::CAPTION, true, self.accent, Message::OpenAvoidedSettings),
        ]
        .spacing(space::XS)
        .align_y(Alignment::Center)
        // On a narrow page the link goes under the words.
        .wrap()
        .into()
    }
}

/// The first `most` of `items` that are not hidden, and how many are not hidden in all.
fn first_shown<T: Clone>(items: &[T], most: usize, hidden: impl Fn(&T) -> bool) -> (Vec<T>, usize) {
    let mut seen = items.iter().filter(|i| !hidden(i));
    let some: Vec<T> = seen.by_ref().take(most).cloned().collect();
    let total = some.len() + seen.count();
    (some, total)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(artists: &[&str], albums: &[&str], songs: &[&str]) -> SearchResult {
        SearchResult {
            artists: artists.iter().map(|n| home::tests::artist(n, 1)).collect(),
            albums: albums.iter().map(|n| home::tests::album(n, "ar")).collect(),
            songs: songs.iter().map(|n| home::tests::song(n, "al", "ar")).collect(),
        }
    }

    fn best(r: &SearchResult, query: &str) -> Option<(char, String)> {
        best_match(r, query).map(|b| match b {
            Best::Artist(a) => ('r', a.name.clone()),
            Best::Album(a) => ('l', a.name.clone()),
            Best::Song(s) => ('s', s.title.clone()),
        })
    }

    #[test]
    fn the_whole_name_wins() {
        let r = found(&["Echo Park"], &["Echoes"], &["Other", "Echo"]);
        assert_eq!(best(&r, " echo "), Some(('s', "Echo".into())));
    }

    #[test]
    fn a_name_that_starts_with_it_beats_a_word_inside() {
        let r = found(&["The Low Suns", "Hollow Tides"], &["Low Light"], &["Low Tide"]);
        assert_eq!(best(&r, "low"), Some(('l', "Low Light".into())));
        // In the middle of a word it is no match worth a box; at the start of one it is, also of several words.
        assert_eq!(best(&found(&["Hollow Tides"], &[], &[]), "low"), None);
        assert_eq!(best(&found(&["Hollow Tides", "The Low Suns"], &[], &[]), "low su"), Some(('r', "The Low Suns".into())));
    }

    #[test]
    fn equals_go_artist_album_song() {
        let r = found(&["Marigold"], &["Marigold"], &["Marigold"]);
        assert_eq!(best(&r, "marigold"), Some(('r', "Marigold".into())));
        assert_eq!(best(&found(&[], &["Marigold"], &["Marigold"]), "marigold"), Some(('l', "Marigold".into())));
        assert_eq!(best(&found(&[], &[], &["Marigold B", "Marigold A"]), "mari"), Some(('s', "Marigold B".into())), "then the search's own order");
    }

    #[test]
    fn accents_and_case_do_not_matter() {
        assert_eq!(best(&found(&["BJÖRK"], &[], &[]), "björk"), Some(('r', "BJÖRK".into())));
        assert_eq!(best(&found(&[], &["Ménage"], &[]), "MENAGE"), Some(('l', "Ménage".into())));
    }

    #[test]
    fn an_artist_without_songs_of_their_own_offers_no_play() {
        let lib = LibrarySnapshot::build(
            vec![home::tests::artist("ar1", 1), home::tests::artist("guest", 0), home::tests::artist("bare", 1)],
            vec![home::tests::album("al1", "ar1"), home::tests::album("empty", "bare")],
            vec![home::tests::song("s1", "al1", "ar1")],
            Vec::new(),
            Default::default(),
            None,
        );
        assert!(matches!(artist_play(Some(&lib), "ar1", "One", true), Some(Message::GroupPlay(GroupKind::Artist, id, name, true)) if id == "ar1" && name == "One"));
        assert!(artist_play(Some(&lib), "guest", "Guest", false).is_none(), "only on other people's albums");
        assert!(artist_play(Some(&lib), "bare", "Bare", false).is_none(), "an album without songs");
        assert!(artist_play(None, "ar1", "One", false).is_none());
    }

    #[test]
    fn only_lyrics_give_no_best_match() {
        assert_eq!(best(&found(&[], &[], &[]), "low"), None);
        assert_eq!(best(&found(&["Low"], &[], &[]), "  "), None);
    }

    #[test]
    fn the_show_all_page_counts_everything_but_copies_only_what_it_shows() {
        let all: Vec<u32> = (0..100).collect();
        let (some, total) = first_shown(&all, 10, |n| n % 2 == 1);
        assert_eq!((some.len(), some[9], total), (10, 18, 50));
        let (some, total) = first_shown(&all, 500, |_| false);
        assert_eq!((some.len(), total), (100, 100));
    }
}
