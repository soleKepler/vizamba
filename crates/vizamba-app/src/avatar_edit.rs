use iced::widget::canvas::{self, fill::Rule, Fill, Frame, Geometry, Path, Stroke};
use iced::{mouse, Color, Point, Radians, Rectangle, Renderer, Size, Theme, Vector};
use image::{imageops::FilterType, DynamicImage, ImageDecoder, RgbaImage};
use vizamba_core::safefile::{self, Refused};

use iced::widget::column;

use super::*;
use crate::ui::theme::avatar as a;

/// The editor's own messages.
#[derive(Debug, Clone)]
pub(super) enum Msg {
    /// The picture is read (an upright, shrunk copy), or why it is not.
    Loaded(Result<std::sync::Arc<RgbaImage>, String>),
    /// The picture was dragged by this much (pixels of the preview).
    Pan(Vector),
    /// The wheel: this many steps of zoom.
    Wheel(f32),
    Zoom(f32),
    /// A quarter turn: -1 or 1.
    Quarter(i8),
    Fine(f32),
    Reset,
    Save,
    /// The saved square (PNG), or why it could not be saved.
    Saved(Result<Vec<u8>, String>),
}

/// How the picture lies under the circle. Lengths are in circle diameters, measured from the circle's middle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct View {
    pub zoom: f32,
    pub quarter: i8,
    /// Degrees, on top of the quarter turns.
    pub fine: f32,
    /// Where the picture's middle is.
    pub pan: Vector,
}

impl Default for View {
    fn default() -> Self {
        View { zoom: a::ZOOM_MIN, quarter: 0, fine: 0.0, pan: Vector::new(0.0, 0.0) }
    }
}

fn rotate(v: Vector, angle: f32) -> Vector {
    let (s, c) = angle.sin_cos();
    Vector::new(v.x * c - v.y * s, v.x * s + v.y * c)
}

impl View {
    /// The turn in radians (clockwise on the screen).
    pub fn angle(&self) -> f32 {
        (self.quarter.rem_euclid(4) as f32 * 90.0 + self.fine).to_radians()
    }

    /// Circle diameters per picture pixel: at no zoom the picture's short side just covers the circle.
    pub fn scale(&self, w: u32, h: u32) -> f32 {
        self.zoom / w.min(h).max(1) as f32
    }

    /// Keep the circle inside the picture: no empty corner shows, whatever the turn.
    pub fn clamp(&mut self, w: u32, h: u32) {
        self.zoom = self.zoom.clamp(a::ZOOM_MIN, a::ZOOM_MAX);
        self.fine = self.fine.clamp(-a::FINE_MAX, a::FINE_MAX);
        let s = self.scale(w, h);
        // The circle's middle in the picture's own axes.
        let c = rotate(Vector::new(-self.pan.x, -self.pan.y), -self.angle());
        let (hx, hy) = (((w as f32 * s - 1.0) / 2.0).max(0.0), ((h as f32 * s - 1.0) / 2.0).max(0.0));
        let c = Vector::new(c.x.clamp(-hx, hx), c.y.clamp(-hy, hy));
        let back = rotate(c, self.angle());
        self.pan = Vector::new(-back.x, -back.y);
    }
}

/// The square the circle shows, `out` pixels a side, made from `work` (bilinear, the picture's edge repeated).
pub(super) fn render(work: &RgbaImage, view: &View, out: u32) -> RgbaImage {
    let (w, h) = work.dimensions();
    let s = view.scale(w, h);
    let angle = view.angle();
    let (sin, cos) = (-angle).sin_cos();
    let mut img = RgbaImage::new(out, out);
    let texel = |x: i64, y: i64| work.get_pixel(x.clamp(0, w as i64 - 1) as u32, y.clamp(0, h as i64 - 1) as u32).0;
    for (u, v, px) in img.enumerate_pixels_mut() {
        let (x, y) = ((u as f32 + 0.5) / out as f32 - 0.5 - view.pan.x, (v as f32 + 0.5) / out as f32 - 0.5 - view.pan.y);
        // Back into the picture's own axes, then to its pixels.
        let (ix, iy) = ((x * cos - y * sin) / s + w as f32 / 2.0 - 0.5, (x * sin + y * cos) / s + h as f32 / 2.0 - 0.5);
        let (x0, y0) = (ix.floor(), iy.floor());
        let (fx, fy) = (ix - x0, iy - y0);
        let (x0, y0) = (x0 as i64, y0 as i64);
        let (a00, a10, a01, a11) = (texel(x0, y0), texel(x0 + 1, y0), texel(x0, y0 + 1), texel(x0 + 1, y0 + 1));
        let mut p = [0u8; 4];
        for c in 0..4 {
            let top = a00[c] as f32 * (1.0 - fx) + a10[c] as f32 * fx;
            let bottom = a01[c] as f32 * (1.0 - fx) + a11[c] as f32 * fx;
            p[c] = (top * (1.0 - fy) + bottom * fy).round().clamp(0.0, 255.0) as u8;
        }
        *px = image::Rgba(p);
    }
    img
}

/// A picture file read, judged and decoded on the calling (worker) thread: upright by its EXIF orientation, and no bigger than
/// `WORK` a side. Only a PNG, JPEG, GIF or WebP of a sane size gets through (`safefile`); an animated one gives its first frame.
pub(super) fn load(path: &std::path::Path) -> Result<RgbaImage, Refused> {
    let bytes = safefile::read_image(path)?;
    decode_work(&bytes).ok_or(Refused::NotAPicture)
}

pub(super) fn decode_work(bytes: &[u8]) -> Option<RgbaImage> {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(safefile::MAX_IMAGE_SIDE);
    limits.max_image_height = Some(safefile::MAX_IMAGE_SIDE);
    limits.max_alloc = Some(a::DECODE_ALLOC);
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    reader.limits(limits.clone());
    let mut decoder = reader.into_decoder().ok()?;
    decoder.set_limits(limits).ok()?;
    let orientation = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder).ok()?;
    img.apply_orientation(orientation);
    if img.width().max(img.height()) > a::WORK {
        img = img.resize(a::WORK, a::WORK, FilterType::Triangle);
    }
    Some(img.to_rgba8())
}

/// The words for a refused file.
pub(super) fn refused_words(why: Refused) -> String {
    match why {
        Refused::Unreadable => i18n::tr("That file could not be read."),
        Refused::NotAFile => i18n::tr("That is not an ordinary file."),
        Refused::TooLarge => i18n::tr("That picture is larger than 10 MB."),
        Refused::NotAPicture => i18n::tr("That file is not a PNG, JPEG, GIF or WebP picture."),
        Refused::TooManyPixels => i18n::tr("That picture has too many pixels (most 8192 a side)."),
        Refused::NotMusic => i18n::tr("That file is not a music file."),
    }
    .to_string()
}

/// The open editor.
pub(super) struct Editor {
    /// The picture, once read; None while it is being read.
    pub work: Option<std::sync::Arc<RgbaImage>>,
    pub handle: Option<iced::widget::image::Handle>,
    pub view: View,
    pub saving: bool,
}

impl Editor {
    pub fn new() -> Self {
        Editor { work: None, handle: None, view: View::default(), saving: false }
    }

    pub fn set(&mut self, work: std::sync::Arc<RgbaImage>) {
        self.handle = Some(iced::widget::image::Handle::from_rgba(work.width(), work.height(), work.as_raw().clone()));
        self.work = Some(work);
        self.view = View::default();
    }

    fn dims(&self) -> (u32, u32) {
        self.work.as_ref().map_or((1, 1), |w| w.dimensions())
    }

    pub fn apply(&mut self, msg: &Msg, circle: f32) {
        let (w, h) = self.dims();
        match msg {
            Msg::Pan(d) => {
                self.view.pan = Vector::new(self.view.pan.x + d.x / circle, self.view.pan.y + d.y / circle);
            }
            Msg::Wheel(steps) => self.view.zoom += steps * a::ZOOM_WHEEL,
            Msg::Zoom(z) => self.view.zoom = *z,
            Msg::Quarter(by) => {
                self.view.quarter = (self.view.quarter + by).rem_euclid(4);
            }
            Msg::Fine(f) => self.view.fine = *f,
            Msg::Reset => self.view = View::default(),
            _ => {}
        }
        self.view.clamp(w, h);
    }
}

/// The preview: the picture under a round mask. Dragging moves it, the wheel zooms.
pub(super) struct Preview<'a> {
    pub editor: &'a Editor,
    pub accent: Color,
}

#[derive(Default)]
pub(super) struct Drag(Option<Point>);

impl canvas::Program<Message> for Preview<'_> {
    type State = Drag;

    fn update(&self, state: &mut Drag, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        use iced::mouse::{Button, Event as M};
        let iced::Event::Mouse(event) = event else { return None };
        match event {
            M::ButtonPressed(Button::Left) => {
                let at = cursor.position_in(bounds)?;
                state.0 = Some(at);
                Some(canvas::Action::request_redraw().and_capture())
            }
            M::CursorMoved { .. } => {
                let (last, at) = (state.0?, cursor.position_in(bounds).or_else(|| cursor.position().map(|p| Point::new(p.x - bounds.x, p.y - bounds.y)))?);
                state.0 = Some(at);
                Some(canvas::Action::publish(Message::PictureEdit(Msg::Pan(at - last))).and_capture())
            }
            M::ButtonReleased(Button::Left) => {
                state.0 = None;
                None
            }
            M::WheelScrolled { delta } if cursor.is_over(bounds) => {
                let steps = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => *y / a::WHEEL_PIXELS,
                };
                Some(canvas::Action::publish(Message::PictureEdit(Msg::Wheel(steps))).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, _state: &Drag, renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let side = bounds.width.min(bounds.height);
        let circle = side - 2.0 * space::M;
        if let (Some(work), Some(handle)) = (&self.editor.work, &self.editor.handle) {
            let v = &self.editor.view;
            let (w, h) = work.dimensions();
            let s = v.scale(w, h) * circle;
            let (dw, dh) = (w as f32 * s, h as f32 * s);
            let middle = Point::new(bounds.width / 2.0 + v.pan.x * circle, bounds.height / 2.0 + v.pan.y * circle);
            frame.draw_image(Rectangle::new(Point::new(middle.x - dw / 2.0, middle.y - dh / 2.0), Size::new(dw, dh)), canvas::Image::new(handle.clone()).rotation(Radians(v.angle())));
        } else {
            frame.fill_rectangle(Point::ORIGIN, bounds.size(), pal().placeholder);
        }
        // The mask: everything outside the circle is dimmed, and the circle has a fine ring.
        let centre = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let mask = Path::new(|b| {
            b.rectangle(Point::ORIGIN, bounds.size());
            b.circle(centre, circle / 2.0);
        });
        frame.fill(&mask, Fill { style: canvas::Style::Solid(alpha(pal().bg_overlay, tint::SCRIM)), rule: Rule::EvenOdd });
        frame.stroke(&Path::circle(centre, circle / 2.0), Stroke::default().with_color(self.accent).with_width(stroke::HAIRLINE));
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, state: &Drag, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if state.0.is_some() {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(bounds) {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::None
        }
    }
}

impl App {
    /// The file was chosen: open the editor and read the picture on a worker thread.
    pub(super) fn open_picture_editor(&mut self, path: std::path::PathBuf) {
        self.pic_edit = Some(Editor::new());
        self.dialog = Some(Dialog::PictureEditor);
        self.spawn(async move {
            let loaded = tokio::task::spawn_blocking(move || load(&path)).await;
            Message::PictureEdit(Msg::Loaded(match loaded {
                Ok(Ok(img)) => Ok(std::sync::Arc::new(img)),
                Ok(Err(why)) => Err(refused_words(why)),
                Err(_) => Err(i18n::tr("That file could not be read.").to_string()),
            }))
        });
    }

    pub(super) fn picture_edit_update(&mut self, msg: Msg) {
        match msg {
            Msg::Loaded(Ok(img)) => {
                if let Some(e) = &mut self.pic_edit {
                    e.set(img);
                }
            }
            Msg::Loaded(Err(words)) => {
                self.pic_edit = None;
                self.dialog = None;
                self.notify(i18n::trf("Could not use that picture: {}", &[words]));
            }
            Msg::Save => {
                let (Some(e), Some(service), Some(client)) = (self.pic_edit.as_mut(), self.activity_client.clone(), self.server.clone()) else { return };
                let Some(work) = e.work.clone().filter(|_| !e.saving) else { return };
                e.saving = true;
                let (view, auth, dir) = (e.view, client.auth_for_service(), data_dir());
                self.spawn(async move {
                    let saved: Result<Vec<u8>, String> = async {
                        let png = tokio::task::spawn_blocking(move || {
                            let square = render(&work, &view, a::OUT);
                            let mut out = std::io::Cursor::new(Vec::new());
                            square.write_to(&mut out, image::ImageFormat::Png).map_err(|e| e.to_string())?;
                            Ok::<_, String>(out.into_inner())
                        })
                        .await
                        .map_err(|e| e.to_string())??;
                        // Kept in the program's own folder, and sent to the service.
                        let file = safefile::inside(&dir, a::FILE).ok_or_else(|| i18n::tr("could not keep the picture").to_string())?;
                        let tmp = file.with_extension("png.tmp");
                        tokio::fs::create_dir_all(&dir).await.map_err(|e| e.to_string())?;
                        tokio::fs::write(&tmp, &png).await.map_err(|e| e.to_string())?;
                        tokio::fs::rename(&tmp, &file).await.map_err(|e| e.to_string())?;
                        let sent = png.clone();
                        service_call(service, auth, move |c| { let b = sent.clone(); Box::pin(async move { c.put_avatar(b).await }) }).await?;
                        Ok(png)
                    }
                    .await;
                    Message::PictureEdit(Msg::Saved(saved))
                });
            }
            Msg::Saved(result) => {
                if let Some(e) = &mut self.pic_edit {
                    e.saving = false;
                }
                match result {
                    Ok(png) => {
                        self.pic_edit = None;
                        self.dialog = None;
                        if let Some(face) = Face::read(png) {
                            self.user_avatars.insert(self.server_user.clone(), face);
                        }
                        self.own_avatar_custom = true;
                        self.notify(i18n::tr("Your picture was saved. Everyone using the activity service sees it."));
                    }
                    Err(e) => self.notify(i18n::trf("Could not save the picture: {}", &[e])),
                }
            }
            other => {
                if let Some(e) = &mut self.pic_edit {
                    e.apply(&other, a::PREVIEW - 2.0 * space::M);
                }
            }
        }
    }

    /// The editor's body: the round preview, the way to move, zoom and turn, and the answer.
    pub(super) fn picture_editor_body(&self) -> Element<'_, Message> {
        let accent = self.accent;
        let Some(e) = &self.pic_edit else { return Space::new().into() };
        let ready = e.work.is_some();
        let preview = iced::widget::canvas(Preview { editor: e, accent }).width(Length::Fixed(a::PREVIEW)).height(Length::Fixed(a::PREVIEW));
        let preview = container(preview).width(Length::Fill).align_x(Alignment::Center);
        let zoom = row![
            tip(icon(ph::MAGNIFYING_GLASS_PLUS, icon_size::S).color(pal().text_secondary), i18n::tr("Zoom")),
            slider(a::ZOOM_MIN..=a::ZOOM_MAX, e.view.zoom, |z| Message::PictureEdit(Msg::Zoom(z))).step(a::ZOOM_STEP).style(slider_style(accent)).height(size::TARGET),
        ]
        .spacing(space::S)
        .align_y(Alignment::Center);
        let turn = row![
            text_button(i18n::tr("-90°").to_string(), accent, false).on_press_maybe(ready.then_some(Message::PictureEdit(Msg::Quarter(-1)))),
            tip(
                slider(-a::FINE_MAX..=a::FINE_MAX, e.view.fine, |f| Message::PictureEdit(Msg::Fine(f))).step(a::FINE_STEP).style(slider_style(accent)).height(size::TARGET),
                &i18n::trf("Turn: {}°", &[format!("{:.1}", e.view.fine)]),
            ),
            text_button(i18n::tr("+90°").to_string(), accent, false).on_press_maybe(ready.then_some(Message::PictureEdit(Msg::Quarter(1)))),
        ]
        .spacing(space::S)
        .align_y(Alignment::Center);
        let buttons = row![
            primary_button(i18n::tr("SAVE"), accent).on_press_maybe((ready && !e.saving).then_some(Message::PictureEdit(Msg::Save))),
            text_button(i18n::tr("RESET").to_string(), accent, false).on_press_maybe(ready.then_some(Message::PictureEdit(Msg::Reset))),
            quiet_button(i18n::tr("CANCEL").to_string(), accent).on_press(Message::CloseDialog),
        ]
        .spacing(space::XS);
        let hint = if !ready {
            i18n::tr("Reading the picture…")
        } else if e.saving {
            i18n::tr("Saving…")
        } else {
            i18n::tr("Drag the picture to move it. Scroll to zoom.")
        };
        column![preview, text(hint).size(ty::CAPTION).color(pal().text_secondary), zoom, turn, buttons].spacing(space::M).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, y| image::Rgba([(x * 255 / (w - 1).max(1)) as u8, (y * 255 / (h - 1).max(1)) as u8, 0, 255]))
    }

    #[test]
    fn at_rest_the_square_is_the_middle_of_the_picture() {
        let src = gradient(200, 100);
        let out = render(&src, &View::default(), 100);
        // The short side fills the circle: the left edge of the square is the picture's x = 50.
        let left = out.get_pixel(0, 50).0;
        assert!((left[0] as i32 - 50 * 255 / 199).abs() <= 3, "{left:?}");
        let right = out.get_pixel(99, 50).0;
        assert!((right[0] as i32 - 150 * 255 / 199).abs() <= 3, "{right:?}");
    }

    #[test]
    fn a_quarter_turn_turns_the_picture() {
        let src = gradient(100, 100);
        let turned = render(&src, &View { quarter: 1, ..View::default() }, 50);
        // Clockwise: what was the left edge is now the top, so red (left to right) now runs top to bottom.
        let (top, bottom) = (turned.get_pixel(25, 2).0, turned.get_pixel(25, 47).0);
        assert!(top[0] < bottom[0], "{top:?} {bottom:?}");
    }

    #[test]
    fn the_circle_never_leaves_the_picture() {
        let mut v = View { zoom: 1.0, pan: Vector::new(5.0, -5.0), ..View::default() };
        v.clamp(200, 100);
        // At no zoom the short side just fits: only the long side may slide, by half the extra.
        assert!(v.pan.y.abs() < 1e-4 && (v.pan.x.abs() - 0.5).abs() < 1e-4, "{:?}", v.pan);
        let mut v = View { zoom: 2.0, fine: 30.0, pan: Vector::new(9.0, 9.0), ..View::default() };
        v.clamp(100, 100);
        // The corners of the circle's square are inside the picture, turned or not.
        let out = render(&gradient(100, 100), &v, 64);
        assert!(out.pixels().all(|p| p.0[3] == 255));
        // Zoom and turn are kept in their ranges.
        let mut v = View { zoom: 99.0, fine: 99.0, ..View::default() };
        v.clamp(10, 10);
        assert_eq!((v.zoom, v.fine), (a::ZOOM_MAX, a::FINE_MAX));
    }

    #[test]
    fn the_saved_square_has_the_fixed_size() {
        assert_eq!(render(&gradient(30, 20), &View::default(), a::OUT).dimensions(), (a::OUT, a::OUT));
    }

    #[test]
    fn an_upright_picture_is_decoded_and_a_big_one_is_shrunk() {
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(3000, 1500).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let work = decode_work(png.get_ref()).unwrap();
        assert_eq!(work.dimensions(), (a::WORK, a::WORK / 2));
        assert!(decode_work(b"MZ\x90\0not a picture").is_none());
    }

    #[test]
    fn a_picture_that_turns_by_its_exif_tag_is_decoded_upright() {
        // A JPEG with orientation 6 (turn 90° clockwise to show): 4 wide, 2 high on disk, 2 wide, 4 high upright.
        let mut jpeg = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(4, 2).write_to(&mut jpeg, image::ImageFormat::Jpeg).unwrap();
        let mut bytes = jpeg.into_inner();
        // APP1 / Exif with one IFD entry, Orientation = 6, big endian, put right after the SOI marker.
        let exif: Vec<u8> = vec![
            0xFF, 0xE1, 0x00, 0x22, b'E', b'x', b'i', b'f', 0, 0, b'M', b'M', 0, 0x2A, 0, 0, 0, 8, 0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0, 0, 0, 0, 0,
        ];
        bytes.splice(2..2, exif);
        let work = decode_work(&bytes).unwrap();
        assert_eq!(work.dimensions(), (2, 4));
    }
}
