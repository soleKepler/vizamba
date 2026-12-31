use iced::border::Radius;
use iced::widget::{column, row};

use super::*;
use crate::namebox::{cover_inks, still_box};

/// A picture this many pixels a side is sharp at the cover's largest on a dense screen.
const PIXELS: u32 = 2 * size::FULL_COVER_MAX as u32;

/// How many of the song's `count` buttons stand beside its name under a cover `side` wide. The others are in the song's menu.
pub(super) fn full_buttons(side: f32, count: usize) -> usize {
    let room = side - 2.0 * space::S - size::FULL_NAME_MIN_W;
    ((room / (size::TARGET + space::XS)).max(0.0) as usize).min(count)
}

impl App {
    /// Does full screen show the cover now? Then its box names the song, and the player bar does not.
    pub(super) fn full_cover_shown(&self) -> bool {
        self.lyrics_full && self.queue.current().is_some_and(|id| self.queue.meta(id).is_some()) && full_cover_most(Size::new(self.window.width, self.full_body_h())).is_some()
    }

    /// The cover `side` wide and its box: the song, its artist (or the countdown to the next song) and the song's own buttons.
    pub(super) fn full_cover_view(&self, side: f32) -> Element<'_, Message> {
        let corners = cover_radius(side);
        let (top, foot) = (Radius::default().top(corners), Radius::default().bottom(corners));
        let id = self.queue_cover(self.playing_row());
        let sharp = self.full_cover.as_ref().filter(|(of, _)| Some(of.as_str()) == id).and_then(|(_, picture)| picture.as_ref());
        let picture = match sharp.or_else(|| id.and_then(|i| self.covers.get(i))) {
            Some(h) => motion::cover_fade(h.clone(), side, top),
            None if self.radio_live() => self.placeholder_cut(side, ph::BROADCAST, top),
            None => self.art_cut(id, side, 1.0, top),
        };
        let inks = cover_inks(id.map(|_| self.accent));
        let (title, artist) = self.queue_entry(self.playing_row());

        // What leaves on a small cover leaves from the end.
        let mut buttons: Vec<Element<'_, Message>> = Vec::new();
        if let Some(song) = self.queue.current().and_then(|id| self.queue.meta(id)).and_then(|m| m.id.clone()) {
            let (starred, words, press) = self.playing_star();
            buttons.push(self.box_action(ph::STAR, starred, words, press, inks));
            buttons.push(self.box_action(ph::LIST_PLUS, false, i18n::tr("Add to playlist"), Some(Message::OpenAddToPlaylist(song, title.clone())), inks));
            if let Some(song) = self.bar_suggest_song() {
                buttons.push(self.box_action(ph::SHARE_NETWORK, false, i18n::tr("Suggest to someone"), Some(Message::OpenSuggest(SuggestItem::Song(Box::new(song)))), inks));
            }
        }
        buttons.push(self.box_action(ph::INFO, false, i18n::tr("Song info"), Some(Message::OpenSongInfo), inks));
        let shown = full_buttons(side, buttons.len());
        buttons.truncate(shown);
        let room = side - 2.0 * space::S - shown as f32 * (size::TARGET + space::XS);

        let words = fit_measured(&title, room, |t| drawn_width(t, ty::SUBTITLE, title_font()));
        let name = match self.current_album_link() {
            Some(album) => self.text_link_over(words, ty::SUBTITLE, Some(title_font()), inks.words, inks.words, album),
            None => cut_tip(&title, &words, text(words.clone()).size(ty::SUBTITLE).font(title_font()).color(inks.words).wrapping(iced::widget::text::Wrapping::None)),
        };
        let artist = self.current_artist_in(fit(&artist, room, ty::CAPTION), ty::CAPTION, room, (inks.words, inks.words, inks.words));
        let names = self.arriving_names(column![clip::clip(name), clip::clip(artist)].spacing(space::XXS));
        let line = row![container(names).width(Length::Fixed(room))].extend(buttons).spacing(space::XS).align_y(Alignment::Center);
        let line = container(line).width(Length::Fixed(side)).height(Length::Fixed(ui::theme::namebox::WIDE_H)).align_y(Alignment::Center).padding([0.0, space::S]);
        mouse_area(column![picture, still_box(inks, Color::WHITE, foot, line)]).on_right_press(Message::SongMenu(SongRef::Current)).into()
    }

    /// The covers kept for the lists are too small for full screen: ask the server for this one larger, once while it is shown.
    pub(super) fn full_cover_tick(&mut self) {
        if !self.full_cover_shown() {
            return;
        }
        let Some(id) = self.queue_cover(self.playing_row()).map(str::to_string) else { return };
        if self.full_cover.as_ref().is_some_and(|(of, _)| *of == id) {
            return;
        }
        self.full_cover = Some((id.clone(), None));
        let (Some(client), false) = (self.server.clone(), id.starts_with("local-")) else { return };
        self.spawn(async move {
            let Ok(bytes) = client.cover_art(&id, COVER_SIZE_FULL).await else { return Message::Noop };
            // Read here, not while a frame is drawn.
            let picture = tokio::task::spawn_blocking(move || {
                let picture = vizamba_core::pictures::decode_limited(&bytes)?;
                let picture = if picture.width().max(picture.height()) > PIXELS { picture.thumbnail(PIXELS, PIXELS) } else { picture }.into_rgba8();
                Some(iced::widget::image::Handle::from_rgba(picture.width(), picture.height(), picture.into_raw()))
            });
            match picture.await {
                Ok(Some(picture)) => Message::FullCover(id, picture),
                _ => Message::Noop,
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_cover_keeps_room_for_the_name() {
        assert_eq!(full_buttons(size::FULL_COVER_MAX, 4), 4);
        assert_eq!(full_buttons(size::FULL_COVER_BESIDE, 4), 4);
        assert_eq!(full_buttons(size::FULL_COVER_MIN, 4), 2, "favourite and add to playlist stay");
        assert_eq!(full_buttons(size::FULL_COVER_MIN, 1), 1, "a station has info only");
    }
}
