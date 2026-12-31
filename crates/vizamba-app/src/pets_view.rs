use iced::widget::{column, row};

use super::*;
use crate::motion::pet::{whole_pixels, Anim, Choice, Kind};
use crate::motion::pet_custom::{self, Why};
use vizamba_core::safefile::{self, Refused};
use crate::ui::theme::pet as pt;

/// One thing chosen on the page.
#[derive(Debug, Clone, Copy)]
pub(super) enum PetChoice {
    Kind(Kind),
    Size(usize),
    Speed(usize),
    Distance(usize),
    /// Open the file picker for the user's own pet.
    AddOwn,
    /// One more or one fewer frame in the strip of the own pet.
    OwnFrames(i32),
    RemoveOwn,
}

impl App {
    pub(super) fn choose_pet(&mut self, choice: PetChoice) -> Option<Task<Message>> {
        match choice {
            PetChoice::Kind(kind) => self.pet_kind = kind,
            PetChoice::Size(i) => self.pet_size = i,
            PetChoice::Speed(i) => self.pet_speed = i,
            PetChoice::Distance(i) => self.pet_distance = i,
            PetChoice::AddOwn => {
                return Some(Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_title(i18n::tr("Choose your pet's picture"))
                            .add_filter(i18n::tr("Pictures"), &["png", "gif"])
                            .pick_file()
                            .await
                            .map(|f| f.path().to_path_buf())
                    },
                    Message::PetOwnPicked,
                ));
            }
            PetChoice::OwnFrames(by) => self.step_own_frames(by),
            PetChoice::RemoveOwn => self.remove_own_pet(),
        }
        None
    }

    /// Where the copy of the user's own picture is kept: a name the program makes, by what the picture is.
    fn own_pet_path(gif: bool) -> std::path::PathBuf {
        data_dir().join(if gif { "own-pet.gif" } else { "own-pet.png" })
    }

    /// Why a picture was not taken, in words.
    fn why_not(why: Why) -> String {
        use pet_custom::Why::*;
        use crate::ui::theme::pet::{OWN_MAX_FRAMES, OWN_MAX_SIDE, OWN_MIN_SIDE};
        match why {
            File(Refused::NotAPicture) | NotAStrip => i18n::tr("Only a PNG strip of frames or an animated GIF can be a pet.").to_string(),
            File(Refused::TooLarge) | File(Refused::TooManyPixels) => i18n::tr("That picture is too big.").to_string(),
            File(_) | Unreadable => i18n::tr("That file could not be read as a picture.").to_string(),
            Divides => i18n::tr("The picture's width does not divide into that many frames.").to_string(),
            TooManyFrames => i18n::trf("A pet can have at most {} frames.", &[OWN_MAX_FRAMES.to_string()]),
            TooBig => i18n::trf("A frame can be at most {} pixels a side.", &[OWN_MAX_SIDE.to_string()]),
            TooSmall => i18n::trf("A frame must be at least {} pixels a side.", &[OWN_MIN_SIDE.to_string()]),
            Empty => i18n::tr("Nothing is drawn in that picture.").to_string(),
        }
    }

    /// Put the picture to use as the own pet; `frames` is the strip's frame count (0: as many square frames as fit).
    fn use_own_pet(&mut self, bytes: Vec<u8>, frames: usize, save: bool) -> Result<(), Why> {
        let (art, info) = pet_custom::pet_of(&bytes, frames)?;
        pet_custom::set(Some(art));
        if save {
            // A copy in the program's folder, so the pet comes back after a restart; the other kind's copy goes.
            let gif = safefile::image_kind(&bytes) == Some(safefile::ImageKind::Gif);
            let _ = std::fs::create_dir_all(data_dir());
            let _ = std::fs::remove_file(Self::own_pet_path(!gif));
            if safefile::write_whole(&Self::own_pet_path(gif), &bytes, true).is_err() {
                self.notify(i18n::tr("Your own pet could not be saved, so it stays only until Vizamba closes."));
            }
        }
        self.pet_own = Some(info);
        self.pet_own_bytes = Some(bytes);
        Ok(())
    }

    /// At the start: the picture kept last time, if it is still there and still fine.
    pub(super) fn load_own_pet(&mut self, frames: usize) {
        for gif in [false, true] {
            let Ok(bytes) = safefile::read_image(&Self::own_pet_path(gif)) else { continue };
            if self.use_own_pet(bytes, frames, false).is_ok() {
                return;
            }
        }
        if self.pet_kind == Kind::Custom {
            self.pet_kind = Kind::default();
        }
    }

    /// What the file the user chose held (or why not).
    pub(super) fn own_pet_read(&mut self, read: Result<Vec<u8>, Refused>) {
        let result = read.map_err(Why::File).and_then(|bytes| self.use_own_pet(bytes, 0, true));
        match result {
            Ok(()) => {
                self.pet_kind = Kind::Custom;
                self.notify(i18n::tr("Your own pet is ready."));
            }
            Err(why) => self.notify(Self::why_not(why)),
        }
    }

    /// One more or fewer frame, passing over the counts the picture's width does not divide into.
    fn step_own_frames(&mut self, by: i32) {
        use crate::ui::theme::pet::OWN_MAX_FRAMES;
        let (Some(info), Some(bytes)) = (self.pet_own, self.pet_own_bytes.clone()) else { return };
        if !info.strip {
            return;
        }
        let mut n = info.frames as i32 + by;
        while (1..=OWN_MAX_FRAMES as i32).contains(&n) {
            if self.use_own_pet(bytes.clone(), n as usize, true).is_ok() {
                return;
            }
            n += by;
        }
    }

    fn remove_own_pet(&mut self) {
        for gif in [false, true] {
            let _ = std::fs::remove_file(Self::own_pet_path(gif));
        }
        pet_custom::set(None);
        self.pet_own = None;
        self.pet_own_bytes = None;
        if self.pet_kind == Kind::Custom {
            self.pet_kind = Kind::default();
        }
        self.notify(i18n::tr("Your own pet was removed."));
    }

    /// The pet as the layer over the window draws it.
    pub(super) fn pet_choice(&self) -> Choice {
        Choice { kind: self.pet_kind, size: self.pet_size, speed: self.pet_speed, distance: self.pet_distance, scale: self.pet_scale() }
    }

    /// How many of the screen's pixels one unit of the program is.
    fn pet_scale(&self) -> f32 {
        self.screen_scale * self.scale()
    }

    pub(super) fn settings_pets(&self) -> Element<'_, Message> {
        let choices = [
            (i18n::tr("Size"), [i18n::tr("Small"), i18n::tr("Medium"), i18n::tr("Large")], self.pet_size, PetChoice::Size as fn(usize) -> PetChoice),
            (i18n::tr("Speed"), [i18n::tr("Slow"), i18n::tr("Normal"), i18n::tr("Fast")], self.pet_speed, PetChoice::Speed),
            (i18n::tr("Distance from the pointer"), [i18n::tr("Near"), i18n::tr("Normal"), i18n::tr("Far")], self.pet_distance, PetChoice::Distance),
        ];
        let mut rows = vec![
            self.setting_switch_row(i18n::tr("Show a pet"), i18n::tr("A cat or a dog follows your pointer."), self.pet, Message::TogglePet),
            self.pet_tiles(),
        ];
        // One line says what the faded tiles and rows need, under the whole group.
        let why = (!self.pet).then(|| self.settings_note(i18n::tr("Switch Show a pet on to choose."), self.detail_colour()));
        for (title, words, chosen, choose) in choices {
            rows.push(if self.pet {
                self.choice_row(title, "", words.map(str::to_string).to_vec(), chosen, size::SYNC_PICK_W, move |i| Message::Pet(choose(i)))
            } else {
                let name = words[chosen.min(words.len() - 1)].to_string();
                self.setting_faded_row(title, "", text_button(name, self.accent, false))
            });
        }
        // Who drew them, with the way to their page; on the rows' edge.
        let credit = row![
            text(i18n::tr("Pet pixel art by")).size(ty::CAPTION).color(pal().text_secondary),
            self.text_link("LuizMelo".to_string(), ty::CAPTION, true, pal().text_secondary, Message::OpenUrl(PET_ART_URL.to_string())),
        ]
        .spacing(space::XS)
        .align_y(Alignment::Center)
        .wrap();
        let notes = column![].push(why).push(container(credit).padding([0.0, space::M + pal().frame])).spacing(space::XS);
        column![self.settings_head(SettingsCategory::Pets), boxed_group(None, rows), notes].spacing(space::M).into()
    }

    pub(super) fn pet_tiles(&self) -> Element<'_, Message> {
        let title = i18n::tr("Which pet");
        self.note_setting(title, "");
        let ink = if self.pet { pal().text_primary } else { pal().text_disabled };
        // Three in a row, two where there is no room for three: both share six evenly.
        let room = self.settings_room().min(size::SETTINGS_CONTENT_W) - 2.0 * space::M;
        let columns = if room >= pt::TILE_COLUMNS as f32 * (pt::TILE + space::XS) - space::XS { pt::TILE_COLUMNS } else { pt::TILE_COLUMNS - 1 };
        let mut col = column![text(title).size(ty::BODY).color(ink)].spacing(space::S);
        for (group, cats) in [(i18n::tr("Cats"), true), (i18n::tr("Dogs"), false)] {
            let label = text(i18n::upper(group)).size(ty::CAPTION).font(body_bold()).color(if self.pet { pal().text_secondary } else { pal().text_disabled });
            let kinds: Vec<Kind> = Kind::ALL.into_iter().filter(|k| k.is_cat() == cats).collect();
            let mut rows = column![].spacing(space::XS);
            for line in kinds.chunks(columns) {
                rows = rows.push(line.iter().fold(row![].spacing(space::XS), |r, &kind| r.push(self.pet_tile(kind))));
            }
            col = col.push(column![label, rows].spacing(space::XS));
        }
        col = col.push(self.own_pet_group());
        let body = container(col).width(Length::Fill).padding(BOX_ROW);
        if self.pet {
            body.into()
        } else {
            mouse_area(body).interaction(mouse::Interaction::NotAllowed).into()
        }
    }

    fn pet_tile(&self, kind: Kind) -> Element<'_, Message> {
        // Found by its own name too.
        self.note_setting(kind.name(), "");
        let art = kind.art();
        let (still, w, h) = &art.sit;
        // Your own pet walks in its tile; the others sit still.
        let (picture, w, h) = if kind == Kind::Custom {
            let count = art.counts()[Anim::Walk as usize].max(1);
            let at = (now_ms() / pt::OWN_FRAME.as_millis() as u64) as usize % count;
            (art.frame(Anim::Walk, at, false).unwrap_or(still), &art.width, &art.height)
        } else {
            (still, w, h)
        };
        // Whole screen pixels, and never more than the small size, so the widest dog stays inside its tile.
        let room = pt::TILE - 2.0 * space::XS;
        let pixel = whole_pixels(pt::TILE_PIXEL.min(room / (*w).max(*h) as f32), self.pet_scale());
        let picture = iced::widget::image(picture.clone())
            .width(Length::Fixed(*w as f32 * pixel))
            .height(Length::Fixed(*h as f32 * pixel))
            .filter_method(iced::widget::image::FilterMethod::Nearest)
            .opacity(if self.pet { 1.0 } else { pt::TILE_FADED });
        let side = Length::Fixed(pt::TILE);
        let stand = container(picture).width(side).height(side).align_x(Alignment::Center).align_y(Alignment::End).padding(Padding { bottom: space::S, ..Padding::ZERO }).clip(true);
        let chosen = self.pet_kind == kind;
        let tile = button(stand)
            .padding(0.0)
            .style(tile_button(self.accent, chosen && self.pet))
            .on_press_maybe(self.pet.then_some(Message::Pet(PetChoice::Kind(kind))));
        tip(tile, kind.name())
    }

    fn own_pet_group(&self) -> Element<'_, Message> {
        let on = self.pet;
        // Found by what it is called.
        self.note_setting(i18n::tr("Add your own pet"), "");
        let label = text(i18n::upper(i18n::tr("Your own"))).size(ty::CAPTION).font(body_bold()).color(if on { pal().text_secondary } else { pal().text_disabled });
        let plus = container(icon(ph::PLUS, icon_size::L).color(if on { pal().text_secondary } else { pal().text_disabled }))
            .width(Length::Fixed(pt::TILE))
            .height(Length::Fixed(pt::TILE))
            .center(Length::Fixed(pt::TILE));
        let add = tip(button(plus).padding(0.0).style(tile_button(self.accent, false)).on_press_maybe(on.then_some(Message::Pet(PetChoice::AddOwn))), i18n::tr("Add your own pet"));
        let mut tiles = row![].spacing(space::XS);
        if self.pet_own.is_some() {
            tiles = tiles.push(self.pet_tile(Kind::Custom));
        }
        tiles = tiles.push(add);
        let mut col = column![label, tiles].spacing(space::XS);
        if let Some(info) = self.pet_own {
            let step = |glyph: char, words: &'static str, by: i32, can: bool| self.item_action(glyph, false, i18n::tr(words), (on && can).then_some(Message::Pet(PetChoice::OwnFrames(by))));
            let mut controls = row![].spacing(space::XS).align_y(Alignment::Center);
            controls = controls.push(text(i18n::trf("Frames: {}", &[info.frames.to_string()])).size(ty::BODY).color(if on { pal().text_primary } else { pal().text_disabled }));
            if info.strip {
                controls = controls
                    .push(step(ph::ARROW_DOWN, "Fewer frames", -1, info.frames > 1))
                    .push(step(ph::ARROW_UP, "More frames", 1, info.frames < crate::ui::theme::pet::OWN_MAX_FRAMES));
            }
            controls = controls.push(text_button(i18n::tr("REMOVE"), self.accent, false).on_press_maybe(on.then_some(Message::Pet(PetChoice::RemoveOwn))));
            col = col.push(controls.wrap().vertical_spacing(space::XS));
        }
        let hint = i18n::trf(
            "A PNG strip with the frames side by side, or an animated GIF: up to {} frames, each up to {} pixels a side. It walks, runs and calls with all of them and rests on the first.",
            &[crate::ui::theme::pet::OWN_MAX_FRAMES.to_string(), crate::ui::theme::pet::OWN_MAX_SIDE.to_string()],
        );
        col.push(text(hint).size(ty::CAPTION).color(self.detail_colour())).into()
    }
}
