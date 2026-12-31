use std::sync::OnceLock;

use iced::widget::image::Handle;

use crate::i18n;

/// The strips of a pet, in the order of [`Anim`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anim {
    Idle,
    Walk,
    Run,
    Sit,
    Sleep,
    Lie,
    Call,
    Stretch,
}

pub const ANIMS: usize = 8;

/// The side of a frame in a cat's strips and in a dog's.
const CAT_CELL: u32 = 50;
const DOG_CELL: u32 = 100;

/// A lying-down strip begins standing; the pet lies down from sitting, so this many frames of it are left out.
const CAT_LIE_FROM: usize = 4;
const DOG_LIE_FROM: usize = 2;

macro_rules! strips {
    ($dir:literal) => {
        [
            include_bytes!(concat!("../../assets/pets/", $dir, "/idle.png")).as_slice(),
            include_bytes!(concat!("../../assets/pets/", $dir, "/walk.png")).as_slice(),
            include_bytes!(concat!("../../assets/pets/", $dir, "/run.png")).as_slice(),
            include_bytes!(concat!("../../assets/pets/", $dir, "/sit.png")).as_slice(),
            include_bytes!(concat!("../../assets/pets/", $dir, "/sleep.png")).as_slice(),
            include_bytes!(concat!("../../assets/pets/", $dir, "/lie.png")).as_slice(),
            include_bytes!(concat!("../../assets/pets/", $dir, "/call.png")).as_slice(),
            include_bytes!(concat!("../../assets/pets/", $dir, "/stretch.png")).as_slice(),
        ]
    };
}

macro_rules! kinds {
    ($($kind:ident $id:literal $cell:ident $name:literal,)+) => {
        /// Which pet. Cats come first.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
        pub enum Kind {
            #[default]
            $($kind,)+
            /// The user's own pet (Settings > Pets > Your own): one picture the user chose, `pet_custom`.
            Custom,
        }

        impl Kind {
            pub const ALL: [Kind; 12] = [$(Kind::$kind,)+];

            /// What the settings file calls it.
            pub fn id(self) -> &'static str {
                match self {
                    $(Kind::$kind => $id,)+
                    Kind::Custom => "custom",
                }
            }

            fn cell(self) -> u32 {
                match self {
                    $(Kind::$kind => $cell,)+
                    Kind::Custom => CAT_CELL,
                }
            }

            fn strips(self) -> [&'static [u8]; ANIMS] {
                match self {
                    $(Kind::$kind => strips!($id),)+
                    Kind::Custom => [&[]; ANIMS],
                }
            }

            /// Its name in the language shown.
            pub fn name(self) -> &'static str {
                match self {
                    $(Kind::$kind => i18n::tr($name),)+
                    Kind::Custom => i18n::tr("Your own pet"),
                }
            }
        }
    };
}

kinds! {
    CatGinger "cat-ginger" CAT_CELL "Ginger cat",
    CatBlack "cat-black" CAT_CELL "Black cat",
    CatCream "cat-cream" CAT_CELL "Brown and cream cat",
    CatGrey "cat-grey" CAT_CELL "Grey and pink cat",
    CatWhite "cat-white" CAT_CELL "White cat",
    CatTabby "cat-tabby" CAT_CELL "Silver tabby cat",
    DogRetriever "dog-retriever" DOG_CELL "Golden retriever",
    DogAkita "dog-akita" DOG_CELL "Akita",
    DogGreatDane "dog-great-dane" DOG_CELL "Great Dane",
    DogSchnauzer "dog-schnauzer" DOG_CELL "Schnauzer",
    DogSaintBernard "dog-saint-bernard" DOG_CELL "Saint Bernard",
    DogHusky "dog-husky" DOG_CELL "Siberian husky",
}

impl Kind {
    /// The pet of this id; the first cat for one that is not known.
    pub fn from_id(id: &str) -> Kind {
        if id == Kind::Custom.id() {
            return Kind::Custom;
        }
        Kind::ALL.into_iter().find(|k| k.id() == id).unwrap_or_default()
    }

    pub fn is_cat(self) -> bool {
        self.cell() == CAT_CELL
    }

    /// Its frames, cut the first time they are asked for.
    pub fn art(self) -> &'static Art {
        static ART: [OnceLock<Art>; 12] = [const { OnceLock::new() }; 12];
        if self == Kind::Custom {
            // Until the user's own picture is loaded (or after it is taken off) the first cat stands in.
            return super::pet_custom::current().unwrap_or_else(|| Kind::default().art());
        }
        ART[self as usize].get_or_init(|| Art::new(self))
    }
}

/// A picture in art pixels, four bytes a pixel.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Bitmap {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) pixels: Vec<u8>,
}

impl Bitmap {
    pub(super) fn alpha(&self, x: u32, y: u32) -> u8 {
        self.pixels[((y * self.width + x) * 4 + 3) as usize]
    }

    /// The box round what is drawn, as left, top, right, bottom (the last two just past it).
    pub(super) fn drawn(&self) -> Option<[u32; 4]> {
        let mut found: Option<[u32; 4]> = None;
        for y in 0..self.height {
            for x in 0..self.width {
                if self.alpha(x, y) > 0 {
                    found = Some(found.map_or([x, y, x + 1, y + 1], |[l, t, r, b]| [l.min(x), t.min(y), r.max(x + 1), b.max(y + 1)]));
                }
            }
        }
        found
    }

    pub(super) fn cut(&self, left: u32, top: u32, width: u32, height: u32) -> Bitmap {
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for y in top..top + height {
            let from = ((y * self.width + left) * 4) as usize;
            pixels.extend_from_slice(&self.pixels[from..from + (width * 4) as usize]);
        }
        Bitmap { width, height, pixels }
    }

    pub(super) fn mirrored(&self) -> Bitmap {
        let mut pixels = Vec::with_capacity(self.pixels.len());
        for row in self.pixels.chunks_exact((self.width * 4) as usize) {
            row.as_chunks::<4>().0.iter().rev().for_each(|p| pixels.extend_from_slice(p));
        }
        Bitmap { width: self.width, height: self.height, pixels }
    }

    pub(super) fn handle(self) -> Handle {
        Handle::from_rgba(self.width, self.height, self.pixels)
    }
}

/// The frames of every strip, all cut to one box: the same ground under each, and the middle of the strip's cell still
/// in the middle, so a mirrored frame stands where the other did. Also the sitting frame cut to itself, for its tile.
struct Cut {
    width: u32,
    height: u32,
    frames: [Vec<Bitmap>; ANIMS],
    sit: Bitmap,
}

fn cut(kind: Kind) -> Cut {
    let cell = kind.cell();
    let strips: [Vec<Bitmap>; ANIMS] = kind.strips().map(|bytes| {
        // The pictures are built into the program and checked by the tests; a broken one would leave the pet unseen.
        let Ok(picture) = image::load_from_memory_with_format(bytes, image::ImageFormat::Png) else { return Vec::new() };
        let picture = picture.into_rgba8();
        let strip = Bitmap { width: picture.width(), height: picture.height(), pixels: picture.into_raw() };
        if strip.height != cell {
            return Vec::new();
        }
        (0..strip.width / cell).map(|i| strip.cut(i * cell, 0, cell, cell)).collect()
    });
    let middle = cell / 2;
    let (mut half, mut top, mut ground) = (1, cell, 1);
    for [l, t, r, b] in strips.iter().flatten().filter_map(Bitmap::drawn) {
        half = half.max(middle.saturating_sub(l)).max(r.saturating_sub(middle));
        top = top.min(t);
        ground = ground.max(b);
    }
    let top = top.min(ground - 1);
    let (width, height) = (half * 2, ground - top);
    let sit = strips[Anim::Sit as usize]
        .first()
        .and_then(|f| f.drawn().map(|[l, t, r, b]| f.cut(l, t, r - l, b - t)))
        .unwrap_or_else(|| Bitmap { width: 1, height: 1, pixels: vec![0; 4] });
    let lie_from = if kind.is_cat() { CAT_LIE_FROM } else { DOG_LIE_FROM };
    let mut at = 0;
    let frames = strips.map(|strip| {
        let from = if at == Anim::Lie as usize { lie_from } else { 0 };
        at += 1;
        strip.iter().skip(from).map(|f| f.cut(middle - half, top, width, height)).collect()
    });
    Cut { width, height, frames, sit }
}

/// One pet, ready to draw.
pub struct Art {
    /// The size of every frame, in art pixels. The ground is its bottom edge and the pet's middle its middle.
    pub width: u32,
    pub height: u32,
    /// Each frame looking right and, mirrored, looking left.
    frames: [Vec<[Handle; 2]>; ANIMS],
    /// The sitting frame cut to itself, and its size.
    pub sit: (Handle, u32, u32),
}

impl Art {
    fn new(kind: Kind) -> Art {
        let Cut { width, height, frames, sit } = cut(kind);
        let frames = frames.map(|strip| strip.into_iter().map(|f| {
            let left = f.mirrored();
            [f.handle(), left.handle()]
        }).collect());
        let (w, h) = (sit.width, sit.height);
        Art { width, height, frames, sit: (sit.handle(), w, h) }
    }

    /// How many frames each strip has, in the order of [`Anim`].
    pub fn counts(&self) -> [usize; ANIMS] {
        std::array::from_fn(|i| self.frames[i].len())
    }

    /// A pet that does one thing: its frames (already cut to one box, on one ground) for walking, running, idling and calling,
    /// its first for everything else.
    pub(super) fn single(width: u32, height: u32, frames: Vec<Bitmap>) -> Art {
        let pair = |f: &Bitmap| {
            let left = f.mirrored();
            [f.clone().handle(), left.handle()]
        };
        let all: Vec<[Handle; 2]> = frames.iter().map(pair).collect();
        let first: Vec<[Handle; 2]> = frames.first().map(pair).into_iter().collect();
        let strip = |anim: Anim| if matches!(anim, Anim::Walk | Anim::Run | Anim::Call) { all.clone() } else { first.clone() };
        let sit = frames.first().and_then(|f| f.drawn().map(|[l, t, r, b]| f.cut(l, t, r - l, b - t))).unwrap_or_else(|| Bitmap { width: 1, height: 1, pixels: vec![0; 4] });
        let (w, h) = (sit.width, sit.height);
        Art {
            width,
            height,
            frames: [strip(Anim::Idle), strip(Anim::Walk), strip(Anim::Run), strip(Anim::Sit), strip(Anim::Sleep), strip(Anim::Lie), strip(Anim::Call), strip(Anim::Stretch)],
            sit: (sit.handle(), w, h),
        }
    }

    pub fn frame(&self, anim: Anim, frame: usize, left: bool) -> Option<&Handle> {
        self.frames[anim as usize].get(frame).map(|pair| &pair[usize::from(left)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pet_has_every_strip_in_frames_of_one_size_on_one_ground() {
        for kind in Kind::ALL {
            let c = cut(kind);
            assert!(c.width <= kind.cell() && c.height < kind.cell() / 2, "{}: {}x{}", kind.id(), c.width, c.height);
            for (i, strip) in c.frames.iter().enumerate() {
                assert!(!strip.is_empty(), "{} strip {i}", kind.id());
                assert!(strip.iter().all(|f| (f.width, f.height) == (c.width, c.height) && f.drawn().is_some()), "{} strip {i}", kind.id());
            }
            // Sitting, sleeping and the last of lying down touch the ground.
            for anim in [Anim::Sit, Anim::Sleep, Anim::Lie] {
                assert_eq!(c.frames[anim as usize].last().unwrap().drawn().unwrap()[3], c.height, "{}", kind.id());
            }
            assert_eq!(c.sit.drawn(), Some([0, 0, c.sit.width, c.sit.height]));
        }
    }

    #[test]
    fn the_strips_divide_into_whole_frames() {
        for kind in Kind::ALL {
            for bytes in kind.strips() {
                let picture = image::load_from_memory(bytes).unwrap();
                assert_eq!((picture.height(), picture.width() % kind.cell()), (kind.cell(), 0), "{}", kind.id());
            }
        }
    }

    #[test]
    fn a_mirrored_frame_turns_about_its_middle() {
        let b = Bitmap { width: 3, height: 1, pixels: vec![1, 1, 1, 9, 2, 2, 2, 9, 3, 3, 3, 0] };
        assert_eq!(b.mirrored().pixels, vec![3, 3, 3, 0, 2, 2, 2, 9, 1, 1, 1, 9]);
        assert_eq!(b.drawn(), Some([0, 0, 2, 1]));
        assert_eq!(b.mirrored().drawn(), Some([1, 0, 3, 1]));
    }

    #[test]
    fn ids_come_back_and_an_unknown_one_is_the_first_cat() {
        for kind in Kind::ALL {
            assert_eq!(Kind::from_id(kind.id()), kind);
        }
        assert_eq!(Kind::from_id("parrot"), Kind::CatGinger);
        assert_eq!(Kind::ALL.iter().filter(|k| k.is_cat()).count(), 6);
        assert!(Kind::ALL[..6].iter().all(|k| k.is_cat()));
    }
}
