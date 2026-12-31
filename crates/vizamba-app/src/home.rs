//! The Home page: its sections, how the user arranged them, and what they show.
//! Pure data and maths (no widgets), so the rules are tested on their own.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use vizamba_storage::model::{Album, Artist, PlayStat, Song};
use vizamba_storage::LibrarySnapshot;

use crate::avoid::Avoided;
use crate::ui::theme::size;

/// The carousels: three Home sections and the albums of an artist page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carousel {
    Albums,
    Playlists,
    Artists,
    /// The albums on an artist's page.
    ArtistAlbums,
    /// Home's recently added albums.
    Recent,
    /// The lyrics cards of the search results.
    Lyrics,
    /// Home's "Made for you": the playlists a ListenBrainz plugin makes on the server.
    MadeForYou,
}

/// How many carousels there are (the arrays that hold each one's place are this long).
pub const CAROUSELS: usize = 7;

impl Carousel {
    pub fn index(self) -> usize {
        self as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HomeAlbums {
    #[serde(alias = "fanned")]
    Cards,
    #[default]
    #[serde(other)]
    Classic,
}

/// What the Albums section of Home draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlbumsLook {
    /// Nothing is played yet: one line says so.
    Empty,
    /// A row of album cards (a `carousel_view` of cards).
    Cards,
    /// The classic carousel (`carousel_view` with its enlarged middle).
    Classic,
}

impl std::fmt::Display for HomeAlbums {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(crate::i18n::tr(self.name()))
    }
}

impl HomeAlbums {
    pub const ALL: [HomeAlbums; 2] = [HomeAlbums::Cards, HomeAlbums::Classic];

    pub fn name(self) -> &'static str {
        match self {
            HomeAlbums::Cards => "Cards",
            HomeAlbums::Classic => "Classic",
        }
    }

    /// Which builder draws the section, for this many albums.
    pub fn look(self, albums: usize) -> AlbumsLook {
        match (self, albums) {
            (_, 0) => AlbumsLook::Empty,
            (HomeAlbums::Cards, _) => AlbumsLook::Cards,
            (HomeAlbums::Classic, _) => AlbumsLook::Classic,
        }
    }
}

/// How Home's three shuffle cards look (Settings > Appearance > Colour and motion): a few covers fanned over the
/// card's foot (the default), or covers all over its picture part on a tilted grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HomeCards {
    Mosaic,
    #[default]
    #[serde(other)]
    Fanned,
}

impl std::fmt::Display for HomeCards {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(crate::i18n::tr(self.name()))
    }
}

impl HomeCards {
    pub const ALL: [HomeCards; 2] = [HomeCards::Fanned, HomeCards::Mosaic];

    pub fn name(self) -> &'static str {
        match self {
            HomeCards::Fanned => "Fanned covers",
            HomeCards::Mosaic => "Covers all over",
        }
    }

    /// How many covers a card is dealt.
    pub fn covers(self) -> usize {
        match self {
            HomeCards::Fanned => size::SHUFFLE_COVERS,
            HomeCards::Mosaic => size::SHUFFLE_COVERS_MOSAIC,
        }
    }
}

/// One block of the Home page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HomeSection {
    Albums,
    Shuffle,
    Songs,
    Playlists,
    MadeForYou,
    Recent,
    Artists,
}

impl HomeSection {
    pub const ALL: [HomeSection; 7] =
        [HomeSection::Albums, HomeSection::Shuffle, HomeSection::Songs, HomeSection::Playlists, HomeSection::MadeForYou, HomeSection::Recent, HomeSection::Artists];

    pub fn name(self) -> &'static str {
        match self {
            HomeSection::Albums => crate::i18n::tr("Most played albums"),
            HomeSection::Shuffle => crate::i18n::tr("Shuffle"),
            HomeSection::Songs => crate::i18n::tr("Most played songs"),
            HomeSection::Playlists => crate::i18n::tr("Playlists"),
            HomeSection::MadeForYou => crate::i18n::tr("Made for you"),
            HomeSection::Recent => crate::i18n::tr("Recently added"),
            HomeSection::Artists => crate::i18n::tr("Artists"),
        }
    }
}

/// Which sections are shown, in what order, and which are pinned in their place.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HomeLayout {
    /// The visible sections, top to bottom.
    pub order: Vec<HomeSection>,
    /// Sections the user deleted; they can be added back.
    pub hidden: Vec<HomeSection>,
    /// Visible sections that keep their place: they cannot be dragged, and others cannot take it.
    pub pinned: Vec<HomeSection>,
}

impl Default for HomeLayout {
    fn default() -> Self {
        HomeLayout { order: HomeSection::ALL.to_vec(), hidden: Vec::new(), pinned: Vec::new() }
    }
}

impl HomeLayout {
    /// Repair what an old or hand-edited file may contain: no duplicates, every section either
    /// shown or hidden, pins only on shown sections.
    pub fn sanitized(mut self) -> HomeLayout {
        let mut seen = Vec::new();
        self.order.retain(|s| {
            let fresh = !seen.contains(s);
            seen.push(*s);
            fresh
        });
        let shown = self.order.clone();
        let mut seen_hidden = Vec::new();
        self.hidden.retain(|s| {
            let fresh = !shown.contains(s) && !seen_hidden.contains(s);
            seen_hidden.push(*s);
            fresh
        });
        // A section that is in neither list (a new one, or a damaged file) goes in after the
        // section that precedes it by default, so an older file gets the Shuffle section after
        // the most played albums.
        for (i, s) in HomeSection::ALL.iter().enumerate() {
            if !self.order.contains(s) && !self.hidden.contains(s) {
                let at = HomeSection::ALL[..i].iter().rev().find_map(|p| self.order.iter().position(|x| x == p)).map_or(0, |k| k + 1);
                self.order.insert(at, *s);
            }
        }
        let order = self.order.clone();
        let mut seen_pins = Vec::new();
        self.pinned.retain(|s| {
            let fresh = order.contains(s) && !seen_pins.contains(s);
            seen_pins.push(*s);
            fresh
        });
        self
    }

    pub fn is_pinned(&self, s: HomeSection) -> bool {
        self.pinned.contains(&s)
    }

    /// Hide a section (it also loses its pin).
    pub fn delete(&mut self, s: HomeSection) {
        if let Some(i) = self.order.iter().position(|x| *x == s) {
            self.order.remove(i);
            self.pinned.retain(|x| *x != s);
            self.hidden.push(s);
        }
    }

    /// Show a hidden section again, at the bottom.
    pub fn restore(&mut self, s: HomeSection) {
        if let Some(i) = self.hidden.iter().position(|x| *x == s) {
            self.hidden.remove(i);
            self.order.push(s);
        }
    }

    /// Pin the section where it is, or unpin it. Returns whether it is pinned now.
    pub fn toggle_pin(&mut self, s: HomeSection) -> bool {
        if !self.order.contains(&s) {
            return false;
        }
        if let Some(i) = self.pinned.iter().position(|x| *x == s) {
            self.pinned.remove(i);
            false
        } else {
            self.pinned.push(s);
            true
        }
    }

    /// Move a section to the place `to` (an index into `order`). Pinned sections neither move nor
    /// get displaced: the others are rearranged among the places that are not pinned.
    /// Returns whether anything changed.
    pub fn move_to(&mut self, s: HomeSection, to: usize) -> bool {
        let Some(from) = self.order.iter().position(|x| *x == s) else { return false };
        if to >= self.order.len() || self.is_pinned(s) || self.is_pinned(self.order[to]) || from == to {
            return false;
        }
        let free: Vec<usize> = (0..self.order.len()).filter(|&i| !self.is_pinned(self.order[i])).collect();
        let mut seq: Vec<HomeSection> = free.iter().map(|&i| self.order[i]).collect();
        let (Some(a), Some(b)) = (free.iter().position(|&i| i == from), free.iter().position(|&i| i == to)) else { return false };
        let item = seq.remove(a);
        seq.insert(b, item);
        for (slot, item) in free.iter().zip(seq) {
            self.order[*slot] = item;
        }
        true
    }
}

/// The numbers other people may see: the plays of server songs only.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shared {
    pub plays: u32,
    pub artists: Vec<(String, u32)>,
    pub genres: Vec<(String, u32)>,
}

/// One album of "Recently added": when it was added, and whether music of this device is in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Added {
    pub album: Album,
    pub at: i64,
    pub here: bool,
}

/// Most albums "Recently added" keeps, for its SHOW ALL page.
pub const RECENT_ALBUMS: usize = 200;

/// Recently added (`vizamba_storage::mix_recent`), without what is avoided.
pub fn mix_recent<'a>(live: &'a [Album], live_added: &HashMap<String, i64>, mine: &'a [Added], avoided: &Avoided, limit: usize) -> Vec<&'a Album> {
    vizamba_storage::mix_recent(live, live_added, mine.iter().map(|m| (&m.album, m.at, m.here)), |a| !avoided.album(a), limit)
}

/// What the sections show, worked out from the library and the local play counts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HomeData {
    pub albums: Vec<Album>,
    /// The most played songs with their play counts.
    pub songs: Vec<(Song, u32)>,
    pub artists: Vec<Artist>,
    pub recent: Vec<Song>,
    /// All plays counted here, and how many different songs they were of.
    pub total_plays: u32,
    pub different_songs: u32,
    /// The most played artists and genres with their plays, for the Profile's graphs.
    pub artist_plays: Vec<(String, u32)>,
    pub genre_plays: Vec<(String, u32)>,
    /// The covers on each genre's card (`genre_covers`).
    pub genre_covers: HashMap<String, Vec<String>>,
    pub shared: Shared,
    /// The dated albums of the library, newest first.
    pub recent_albums: Vec<Added>,
    /// Plays counted here for each album that has any.
    pub album_plays: HashMap<String, u32>,
}

/// Names and how often each was played.
type Plays = Vec<(String, u32)>;

/// The most played artists and genres with their plays.
fn charts<'a>(lib: &LibrarySnapshot, stats: impl Iterator<Item = &'a PlayStat>, avoided: &Avoided) -> (Plays, Plays) {
    let mut artists = HashMap::new();
    let mut genres: HashMap<String, u32> = HashMap::new();
    for stat in stats {
        let Some(song) = lib.listed(&stat.song_id).filter(|s| !avoided.song(s)) else { continue };
        if let Some(id) = &song.artist_id {
            tally(&mut artists, id, stat);
        }
        if let Some(g) = song.genre.as_deref().filter(|g| !g.is_empty()) {
            *genres.entry(g.to_string()).or_default() += stat.count;
        }
    }
    let artists = artists.iter().filter_map(|(id, (n, _))| lib.artists.iter().find(|a| &a.id == id).map(|a| (a.name.clone(), *n))).collect();
    let top = |mut rows: Vec<(String, u32)>| {
        rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        rows.truncate(CHART_ROWS);
        rows
    };
    (top(artists), top(genres.into_iter().collect()))
}

/// The covers on one of Home's cards, from (what it belongs to, cover) pairs: one for each thing, at most
/// `most`, picked by `seed`.
pub fn deal_covers<'a>(covers: impl Iterator<Item = (&'a str, &'a str)>, seed: u64, most: usize) -> Vec<String> {
    let mut seen = HashSet::new();
    let each: Vec<&str> = covers.filter(|(of, _)| seen.insert(*of)).map(|(_, cover)| cover).collect();
    crate::playlist::shuffled(each, seed).into_iter().take(most).map(str::to_string).collect()
}

/// The covers on each genre's card, by the genre's name: at most `most`, one for an album and no cover twice, the most played
/// albums first, then in the library's order. A genre without covers is left out.
pub fn genre_covers(lib: &LibrarySnapshot, album_plays: &HashMap<String, u32>, avoided: &Avoided, most: usize) -> HashMap<String, Vec<String>> {
    // One look at the songs says which albums are of which genre, however many genres there are.
    let mut genres: HashMap<&str, HashSet<&str>> = HashMap::new();
    for s in &lib.songs {
        if let Some(album) = s.album_id.as_deref() {
            genres.entry(album).or_default().insert(s.genre_key());
        }
    }
    let mut albums: Vec<&Album> = lib.albums.iter().filter(|a| a.cover_art.is_some() && !avoided.album(a)).collect();
    albums.sort_by_key(|a| std::cmp::Reverse(album_plays.get(&a.id).copied().unwrap_or(0)));
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    for a in albums {
        let Some(cover) = &a.cover_art else { continue };
        for genre in genres.get(a.id.as_str()).into_iter().flatten() {
            let covers = out.entry((*genre).to_string()).or_default();
            if covers.len() < most && !covers.contains(cover) {
                covers.push(cover.clone());
            }
        }
    }
    out
}

/// Keys ranked by their total plays (ties: played most recently, then by key).
fn rank(totals: HashMap<String, (u32, u64)>) -> Vec<String> {
    let mut rows: Vec<(String, (u32, u64))> = totals.into_iter().collect();
    rows.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(b.1 .1.cmp(&a.1 .1)).then(a.0.cmp(&b.0)));
    rows.into_iter().map(|(k, _)| k).collect()
}

/// Add a song's plays to its album's / artist's totals.
fn tally(map: &mut HashMap<String, (u32, u64)>, key: &str, stat: &PlayStat) {
    let e = map.entry(key.to_string()).or_insert((0, 0));
    e.0 = e.0.saturating_add(stat.count);
    e.1 = e.1.max(stat.last_ms);
}

pub const TOP_SONGS: usize = 10;
pub const RECENT_SONGS: usize = 100;
/// Most songs a shuffle puts in the queue.
pub const SHUFFLE_QUEUE_MAX: usize = 200;
pub const CAROUSEL_ITEMS: usize = 20;

/// The Home content: most played songs, albums and artists by local play counts; artists
/// are topped up with the biggest ones so the section is never empty.
/// How many bars a Profile graph shows.
const CHART_ROWS: usize = 5;

pub fn build(lib: &LibrarySnapshot, stats: &[PlayStat], avoided: &Avoided) -> HomeData {
    let mut albums = HashMap::new();
    let mut artists = HashMap::new();
    let mut songs = Vec::new();
    let mut by_time: Vec<&PlayStat> = stats.iter().collect();
    by_time.sort_by(|a, b| b.last_ms.cmp(&a.last_ms).then(a.song_id.cmp(&b.song_id)));
    let recent: Vec<Song> = by_time.iter().filter_map(|s| lib.song(&s.song_id).cloned()).take(RECENT_SONGS).collect();
    for stat in stats {
        let Some(song) = lib.listed(&stat.song_id) else { continue };
        if avoided.song(song) {
            continue;
        }
        if songs.len() < TOP_SONGS {
            songs.push((song.clone(), stat.count));
        }
        if let Some(id) = &song.album_id {
            tally(&mut albums, id, stat);
        }
        if let Some(id) = &song.artist_id {
            tally(&mut artists, id, stat);
        }
    }
    let (artist_plays, genre_plays) = charts(lib, stats.iter(), avoided);
    let of_server = || stats.iter().filter(|s| !vizamba_storage::is_local(&s.song_id));
    let (shared_artists, shared_genres) = charts(lib, of_server(), avoided);
    let shared = Shared { plays: of_server().map(|s| s.count).sum(), artists: shared_artists, genres: shared_genres };
    let album_plays: HashMap<String, u32> = albums.iter().map(|(id, (n, _))| (id.clone(), *n)).collect();
    let albums: Vec<Album> = rank(albums).iter().filter_map(|id| lib.album(id).cloned()).filter(|a| !avoided.album(a)).take(CAROUSEL_ITEMS).collect();
    let mut played: Vec<Artist> = rank(artists)
        .iter()
        .filter_map(|id| lib.artists.iter().find(|a| &a.id == id).cloned())
        .filter(|a| !avoided.artist(&a.id))
        .take(CAROUSEL_ITEMS)
        .collect();
    if played.len() < CAROUSEL_ITEMS {
        let mut rest: Vec<&Artist> = lib.artists.iter().filter(|a| !avoided.artist(&a.id) && !played.iter().any(|p| p.id == a.id)).collect();
        rest.sort_by(|a, b| b.album_count.cmp(&a.album_count).then(a.name.cmp(&b.name)));
        played.extend(rest.into_iter().take(CAROUSEL_ITEMS - played.len()).cloned());
    }
    let recent_albums =
        lib.recently_added().into_iter().filter(|(a, ..)| !avoided.album(a)).take(RECENT_ALBUMS).map(|(a, at, here)| Added { album: a.clone(), at, here }).collect();
    let genre_covers = genre_covers(lib, &album_plays, avoided, crate::ui::theme::size::SHUFFLE_COVERS);
    HomeData { genre_covers, albums, songs, artists: played, recent, total_plays: stats.iter().map(|s| s.count).sum(), different_songs: stats.len() as u32, artist_plays, genre_plays, shared, recent_albums, album_plays }
}

/// Where each item of a carousel sits, and how far the row is scrolled.
#[derive(Debug, Clone, PartialEq)]
pub struct CarouselLayout {
    /// `(x, width)` of every item, in row coordinates.
    pub boxes: Vec<(f32, f32)>,
    /// The row coordinate at the carousel's left edge.
    pub left: f32,
    /// The furthest the row can scroll: past it there would be an empty gap at the right.
    pub max_left: f32,
}

/// `pos` is the (fractional, animated) index of the selected item: that item is as wide as
/// `large` and, unless the row has run out, sits at the left edge; the others are `small`.
/// Items grow and shrink with their distance from `pos`, so everything slides smoothly while
/// `pos` moves. The row never scrolls past its end: with no more content to the right the last
/// items stay where they are (`view_w` is the visible width).
pub fn carousel_layout(count: usize, pos: f32, small: f32, large: f32, gap: f32, view_w: f32) -> CarouselLayout {
    if count == 0 {
        return CarouselLayout { boxes: Vec::new(), left: 0.0, max_left: 0.0 };
    }
    let pos = pos.clamp(0.0, (count - 1) as f32);
    let mut boxes = Vec::with_capacity(count);
    let mut x = 0.0;
    for i in 0..count {
        let focus = (1.0 - (i as f32 - pos).abs()).clamp(0.0, 1.0);
        let w = small + (large - small) * focus;
        boxes.push((x, w));
        x += w + gap;
    }
    let total = x - gap;
    let max_left = (total - view_w).max(0.0);
    let k = pos.floor() as usize;
    let frac = pos - pos.floor();
    let wanted = boxes[k].0 + if k + 1 < count { frac * (boxes[k].1 + gap) } else { 0.0 };
    CarouselLayout { boxes, left: wanted.min(max_left), max_left }
}

/// How Recently added lies on a page `content_w` wide: its columns, and its rows (always two).
pub fn recent_page(content_w: f32) -> (usize, usize) {
    let columns = if content_w >= crate::ui::theme::bp::COLUMNS_W {
        3
    } else if content_w >= crate::ui::theme::bp::COMPACT_W {
        2
    } else {
        1
    };
    (columns, 2)
}

/// How many pages of that `n` albums make; one when there are none.
pub fn recent_pages(n: usize, content_w: f32) -> usize {
    let (columns, rows) = recent_page(content_w);
    n.div_ceil(columns * rows).max(1)
}

/// Can a row standing at `at` go back and on, when `max` is its last place?
pub fn can_step(at: usize, max: usize) -> (bool, bool) {
    (at > 0, at < max)
}

/// Like `carousel_layout`, but the selected item is in the exact middle of the view once there are enough items before
/// it. Until then the row does not scroll: its first item stands `lead` in from the view's left edge. At the list's end
/// there is empty room on the right.
pub fn carousel_layout_centred(count: usize, pos: f32, small: f32, large: f32, gap: f32, view_w: f32, lead: f32) -> CarouselLayout {
    if count == 0 {
        return CarouselLayout { boxes: Vec::new(), left: 0.0, max_left: 0.0 };
    }
    let pos = pos.clamp(0.0, (count - 1) as f32);
    let mut boxes = Vec::with_capacity(count);
    let mut x = 0.0;
    for i in 0..count {
        let focus = (1.0 - (i as f32 - pos).abs()).clamp(0.0, 1.0);
        let w = small + (large - small) * focus;
        boxes.push((x, w));
        x += w + gap;
    }
    let k = pos.floor() as usize;
    let frac = pos - pos.floor();
    let centre = |i: usize| boxes[i].0 + boxes[i].1 / 2.0;
    let next = (k + 1).min(count - 1);
    let middle = centre(k) + (centre(next) - centre(k)) * frac;
    CarouselLayout { boxes, left: (middle - view_w / 2.0).max(-lead), max_left: 0.0 }
}

/// The size of the non-selected items so that an odd number of items (the selected one and the
/// same number on each side) exactly fills `view_w`: the one closest to `preferred`.
pub fn fit_small(view_w: f32, large: f32, gap: f32, preferred: f32) -> f32 {
    let mut best = preferred;
    let mut best_off = f32::MAX;
    for k in 1..=8 {
        let small = (view_w - large - 2.0 * k as f32 * gap) / (2.0 * k as f32);
        if small < preferred * 0.5 {
            break;
        }
        let off = (small - preferred).abs();
        if off < best_off {
            best_off = off;
            best = small;
        }
    }
    best.max(preferred * 0.5)
}

/// The first selection at which the row has scrolled as far as it can; stepping further would
/// move nothing (for carousels whose selection only means "scrolled to here").
pub fn last_useful_selection(count: usize, small: f32, large: f32, gap: f32, view_w: f32) -> usize {
    for p in 0..count {
        let l = carousel_layout(count, p as f32, small, large, gap, view_w);
        if l.left >= l.max_left - 0.5 {
            return p;
        }
    }
    count.saturating_sub(1)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    pub(crate) fn song(id: &str, album: &str, artist: &str) -> Song {
        serde_json::from_value(json!({"id": id, "title": id, "albumId": album, "artistId": artist})).unwrap()
    }
    pub(crate) fn album(id: &str, artist: &str) -> Album {
        serde_json::from_value(json!({"id": id, "name": id, "artistId": artist})).unwrap()
    }
    pub(crate) fn artist(id: &str, albums: u32) -> Artist {
        serde_json::from_value(json!({"id": id, "name": id, "albumCount": albums})).unwrap()
    }
    fn stat(id: &str, count: u32, last: u64) -> PlayStat {
        PlayStat { song_id: id.into(), count, last_ms: last }
    }

    /// An album with one song of `genre`, its cover named after it.
    fn of_genre(n: usize, genre: &str) -> (Album, Song) {
        let mut a = album(&format!("al{n}"), "ar1");
        a.cover_art = Some(format!("c{n}"));
        let mut s = song(&format!("s{n}"), &a.id, "ar1");
        s.genre = Some(genre.into());
        (a, s)
    }

    #[test]
    fn a_genre_deals_three_different_albums() {
        let (mut albums, mut songs): (Vec<Album>, Vec<Song>) = (0..5).map(|n| of_genre(n, "Folk")).unzip();
        // The fourth has the first one's cover, a second song of the first album deals it no second time.
        albums[3].cover_art = Some("c0".into());
        songs.push(Song { id: "again".into(), ..songs[0].clone() });
        let lib = LibrarySnapshot::build(vec![artist("ar1", 5)], albums, songs, Vec::new(), Default::default(), None);
        let plays = HashMap::from([("al4".to_string(), 9), ("al2".to_string(), 3)]);
        let dealt = genre_covers(&lib, &plays, &Avoided::default(), 3);
        assert_eq!(dealt["Folk"], ["c4", "c2", "c0"], "the most played first, then the library's order");
        assert_eq!(dealt, genre_covers(&lib, &plays, &Avoided::default(), 3));
        let mut avoided = Avoided::default();
        avoided.toggle(crate::avoid::Item { kind: crate::avoid::Kind::Album, id: "al4".into(), name: "al4".into() });
        assert_eq!(genre_covers(&lib, &plays, &avoided, 3)["Folk"], ["c2", "c0", "c1"]);
    }

    #[test]
    fn a_genre_of_one_album_has_one_cover() {
        let (a, s) = of_genre(1, "Jazz");
        let (mut bare, other) = of_genre(2, "Noise");
        bare.cover_art = None;
        let lib = LibrarySnapshot::build(vec![artist("ar1", 2)], vec![a, bare], vec![s, other], Vec::new(), Default::default(), None);
        let dealt = genre_covers(&lib, &HashMap::new(), &Avoided::default(), 3);
        assert_eq!(dealt["Jazz"], ["c1"]);
        assert!(!dealt.contains_key("Noise"), "no cover: the card has only its name");
    }

    #[test]
    fn thousands_of_genres_are_dealt_once() {
        let (albums, songs) = (0..4000).map(|n| of_genre(n, &format!("Genre {n}"))).unzip();
        let lib = LibrarySnapshot::build(vec![artist("ar1", 4000)], albums, songs, Vec::new(), Default::default(), None);
        // With the rest of Home, off the drawing thread, and kept until the library or the plays change.
        let data = build(&lib, &[], &Avoided::default());
        assert_eq!((data.genre_covers.len(), data.genre_covers["Genre 3999"].as_slice()), (4000, ["c3999".to_string()].as_slice()));
    }

    #[test]
    fn local_plays_stay_out_of_the_shared_numbers() {
        let mut mine = song("local:s:x", "local:b:y", "local:a:z");
        mine.genre = Some("Mine".into());
        let mut theirs = song("s1", "al1", "ar1");
        theirs.genre = Some("Folk".into());
        let artists = vec![artist("ar1", 1), artist("local:a:z", 1)];
        let albums = vec![album("al1", "ar1"), album("local:b:y", "local:a:z")];
        let lib = LibrarySnapshot::build(artists, albums, vec![theirs, mine], Vec::new(), Default::default(), None);
        let data = build(&lib, &[stat("local:s:x", 7, 2), stat("s1", 2, 1)], &Avoided::default());
        assert_eq!(data.total_plays, 9, "Home counts everything");
        assert_eq!(data.shared, Shared { plays: 2, artists: vec![("ar1".into(), 2)], genres: vec![("Folk".into(), 2)] });
    }

    #[test]
    fn home_works_from_local_songs_alone() {
        let dir = std::env::temp_dir().join(format!("vizamba-home-local-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let storage = vizamba_storage::Storage::open(&dir.join("db.redb")).unwrap();
        let file = |key: &str, title: &str, album: &str, modified: i64| vizamba_storage::LocalFile {
            key: key.into(),
            title: title.into(),
            artist: Some("Halden".into()),
            album: Some(album.into()),
            genre: Some("Folk".into()),
            modified,
            ..Default::default()
        };
        let files = [file("/m/a.flac", "A", "Dry Ice", 100), file("/m/b.flac", "B", "Attic", 200)];
        storage.library().set_local_files(&files).unwrap();
        let a = vizamba_storage::local_song_id("/m/a.flac");
        let stats = [stat(&a, 3, 1)];
        let alone = build(&storage.library().snapshot_with(true).unwrap(), &stats, &Avoided::default());
        assert_eq!(alone.songs.iter().map(|(s, n)| (s.title.as_str(), *n)).collect::<Vec<_>>(), [("A", 3)]);
        assert_eq!(alone.albums.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Dry Ice"]);
        assert_eq!(alone.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Halden"]);
        assert_eq!((&alone.artist_plays[..], &alone.genre_plays[..]), (&[("Halden".to_string(), 3)][..], &[("Folk".to_string(), 3)][..]));
        assert_eq!(alone.recent_albums.iter().map(|r| r.album.name.as_str()).collect::<Vec<_>>(), ["Attic", "Dry Ice"]);
        // Kept apart from a server's library: the play is counted and in the history, but Home's lists leave the song out,
        // also where it matches the server's artist and album.
        let server = vizamba_storage::SyncData { artists: vec![artist("ar1", 1)], albums: vec![serde_json::from_value(json!({"id": "al1", "name": "Dry Ice", "artist": "ar1", "artistId": "ar1"})).unwrap()], ..Default::default() };
        storage.library().replace_all(&server, 1).unwrap();
        let mut matching = file("/m/a.flac", "A", "Dry Ice", 100);
        matching.artist = Some("ar1".into());
        storage.library().set_local_files(&[matching]).unwrap();
        let apart = build(&storage.library().snapshot_with(false).unwrap(), &stats, &Avoided::default());
        assert!(apart.songs.is_empty() && apart.albums.is_empty() && apart.artist_plays.is_empty() && apart.genre_plays.is_empty(), "{apart:?}");
        assert_eq!((apart.total_plays, apart.recent.len()), (3, 1));
        assert!(apart.recent_albums.is_empty());
        drop(storage);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn recently_added_mixes_both_by_date() {
        let added = |id: &str, at: i64, here: bool| Added { album: album(id, "ar"), at, here };
        // The server's own newest list: "new" arrived after the last sync and has no date at all.
        let live = [album("new", "ar"), album("al1", "ar"), album("al2", "ar")];
        let live_added = [("al1".to_string(), 300), ("al2".to_string(), 100)].into();
        let mine = [added("al1", 500, true), added("gone", 400, false), added("local:b:x", 200, true)];
        let ids = |live: &[Album], limit: usize, avoided: &Avoided| mix_recent(live, &live_added, &mine, avoided, limit).iter().map(|a| a.id.clone()).collect::<Vec<_>>();
        let none = Avoided::default();
        assert_eq!(ids(&live, 10, &none), ["new", "al1", "local:b:x", "al2"], "this device's music joins by date; an album the server no longer lists does not come back");
        assert_eq!(ids(&live, 2, &none), ["new", "al1"]);
        // Without the server's list, what this device knows.
        assert_eq!(ids(&[], 10, &none), ["al1", "gone", "local:b:x"]);
        let mut avoided = Avoided::default();
        avoided.toggle(crate::avoid::Item { kind: crate::avoid::Kind::Album, id: "al1".into(), name: "al1".into() });
        assert_eq!(ids(&live, 10, &avoided), ["new", "local:b:x", "al2"]);
    }

    #[test]
    fn deleted_sections_come_back_at_the_bottom() {
        use HomeSection::*;
        let mut l = HomeLayout::default();
        assert_eq!(l.order, [Albums, Shuffle, Songs, Playlists, MadeForYou, Recent, Artists], "shuffle comes after the most played albums, made for you and recently added right above the artists");
        l.delete(Songs);
        assert_eq!(l.order, [Albums, Shuffle, Playlists, MadeForYou, Recent, Artists]);
        assert_eq!(l.hidden, [Songs]);
        l.restore(Songs);
        assert_eq!(l.order, [Albums, Shuffle, Playlists, MadeForYou, Recent, Artists, Songs]);
        assert!(l.hidden.is_empty());
    }

    #[test]
    fn moving_sections_skips_pinned_places() {
        use HomeSection::*;
        let mut l = HomeLayout::default(); // Albums Shuffle Songs Playlists MadeForYou Recent Artists
        assert!(l.toggle_pin(Songs));
        assert!(l.move_to(Artists, 0));
        assert_eq!(l.order, [Artists, Albums, Songs, Shuffle, Playlists, MadeForYou, Recent]); // Songs kept index 2
        assert!(!l.move_to(Songs, 4), "a pinned section cannot be moved");
        assert!(!l.move_to(Albums, 2), "nothing can be dropped on a pinned place");
        assert!(!l.move_to(Albums, 1), "dropping on its own place does nothing");
        assert!(l.move_to(Albums, 4));
        assert_eq!(l.order, [Artists, Shuffle, Songs, Playlists, Albums, MadeForYou, Recent]);
    }

    #[test]
    fn deleting_a_section_unpins_it_and_a_damaged_layout_is_repaired() {
        use HomeSection::*;
        let mut l = HomeLayout::default();
        l.toggle_pin(Albums);
        l.delete(Albums);
        assert!(!l.is_pinned(Albums));
        let broken = HomeLayout { order: vec![Songs, Songs], hidden: vec![Songs, Albums], pinned: vec![Artists, Songs] }.sanitized();
        assert_eq!(broken.order, [Shuffle, Songs, Playlists, MadeForYou, Recent, Artists]);
        assert_eq!(broken.hidden, [Albums]);
        assert_eq!(broken.pinned, [Artists, Songs]);
        // A layout saved before the Shuffle section existed gets it after the albums.
        let old = HomeLayout { order: vec![Albums, Songs, Playlists, Artists], hidden: vec![], pinned: vec![] }.sanitized();
        assert_eq!(old.order, [Albums, Shuffle, Songs, Playlists, MadeForYou, Recent, Artists], "a layout saved before Made for you and Recently added existed gets them right above the artists");
        let twice = HomeLayout { order: vec![Albums, Songs], hidden: vec![Artists, Playlists, Artists], pinned: vec![Albums, Songs, Albums] }.sanitized();
        assert_eq!(twice.hidden, [Artists, Playlists]);
        assert_eq!(twice.pinned, [Albums, Songs]);
        let mut twice = twice;
        assert!(!twice.toggle_pin(Albums));
        assert!(!twice.is_pinned(Albums));
    }

    #[test]
    fn home_data_ranks_by_local_plays() {
        let lib = LibrarySnapshot::build(
            vec![artist("ar1", 1), artist("ar2", 5), artist("ar3", 2)],
            vec![album("al1", "ar1"), album("al2", "ar2")],
            vec![song("s1", "al1", "ar1"), song("s2", "al1", "ar1"), song("s3", "al2", "ar2")],
            Vec::new(),
            Default::default(),
            None,
        );
        // al1's songs total 5 plays, al2's one song 4.
        let data = build(&lib, &[stat("s1", 3, 10), stat("s3", 4, 20), stat("s2", 2, 30), stat("gone", 99, 40)], &Avoided::default());
        assert_eq!(data.songs.iter().map(|(s, n)| (s.id.as_str(), *n)).collect::<Vec<_>>(), [("s1", 3), ("s3", 4), ("s2", 2)]);
        assert_eq!(data.albums.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["al1", "al2"]);
        // Artists: played ones first, then the rest by album count.
        assert_eq!(data.artists.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["ar1", "ar2", "ar3"]);
        let empty = build(&lib, &[], &Avoided::default());
        assert!(empty.songs.is_empty() && empty.albums.is_empty());
        assert_eq!(empty.artists.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["ar2", "ar3", "ar1"]);
    }

    #[test]
    fn avoided_things_are_left_out_of_what_is_suggested_and_history_lists_the_latest_first() {
        use crate::avoid::{Item, Kind};
        let lib = LibrarySnapshot::build(
            vec![artist("ar1", 1), artist("ar2", 5)],
            vec![album("al1", "ar1"), album("al2", "ar2")],
            vec![song("s1", "al1", "ar1"), song("s2", "al1", "ar1"), song("s3", "al2", "ar2")],
            Vec::new(),
            Default::default(),
            None,
        );
        let stats = [stat("s1", 3, 10), stat("s3", 4, 20), stat("s2", 2, 30)];
        let mut avoided = Avoided::default();
        avoided.toggle(Item { kind: Kind::Artist, id: "ar1".into(), name: "ar1".into() });
        let data = build(&lib, &stats, &avoided);
        assert_eq!(data.songs.iter().map(|(s, _)| s.id.as_str()).collect::<Vec<_>>(), ["s3"]);
        assert_eq!(data.albums.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["al2"]);
        assert_eq!(data.artists.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["ar2"]);
        assert_eq!(data.recent.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["s2", "s3", "s1"], "history is a record: nothing is left out of it");
    }

    #[test]
    fn the_selected_carousel_item_is_big_and_at_the_left_edge() {
        let l = carousel_layout(5, 0.0, 100.0, 200.0, 16.0, 100.0);
        assert_eq!(l.left, 0.0);
        assert_eq!(l.boxes[0], (0.0, 200.0));
        assert_eq!(l.boxes[1], (216.0, 100.0));
        for p in 0..5 {
            let l = carousel_layout(5, p as f32, 100.0, 200.0, 16.0, 100.0);
            assert_eq!(l.boxes[p].0, l.left, "item {p} starts at the left edge");
            assert_eq!(l.boxes[p].1, 200.0);
        }
    }

    #[test]
    fn the_carousel_slides_smoothly_between_items() {
        let a = carousel_layout(4, 1.0, 100.0, 200.0, 16.0, 100.0).left;
        let m = carousel_layout(4, 1.5, 100.0, 200.0, 16.0, 100.0).left;
        let b = carousel_layout(4, 2.0, 100.0, 200.0, 16.0, 100.0).left;
        assert!(a < m && m < b);
        assert_eq!(carousel_layout(0, 0.0, 100.0, 200.0, 16.0, 100.0).boxes.len(), 0);
        // Beyond the end it stops on the last item.
        assert_eq!(carousel_layout(3, 9.0, 100.0, 200.0, 16.0, 100.0), carousel_layout(3, 2.0, 100.0, 200.0, 16.0, 100.0));
    }

    #[test]
    fn the_row_stops_when_there_is_no_more_content() {
        // Five items of 100 (+10 gaps) are 540 wide; in a 250 wide view the row scrolls 290 at most.
        let end = carousel_layout(5, 4.0, 100.0, 100.0, 10.0, 250.0);
        assert_eq!(end.max_left, 290.0);
        assert_eq!(end.left, 290.0);
        let near_end = carousel_layout(5, 3.0, 100.0, 100.0, 10.0, 250.0);
        assert_eq!(near_end.left, 290.0, "already as far as it goes");
        assert_eq!(carousel_layout(5, 1.0, 100.0, 100.0, 10.0, 250.0).left, 110.0);
        // The last selection that still moves the row, and a row that fits needs no scrolling.
        assert_eq!(last_useful_selection(5, 100.0, 100.0, 10.0, 250.0), 3);
        assert_eq!(carousel_layout(2, 1.0, 100.0, 100.0, 10.0, 500.0).left, 0.0);
        assert_eq!(last_useful_selection(2, 100.0, 100.0, 10.0, 500.0), 0);
    }

    #[test]
    fn recently_added_shows_two_rows() {
        for (w, cols) in [(998.0, 3), (678.0, 3), (640.0, 3), (639.0, 2), (600.0, 2), (440.0, 2), (298.0, 1)] {
            assert_eq!(recent_page(w), (cols, 2), "{w}");
        }
    }

    #[test]
    fn the_arrows_page_through_recently_added() {
        // Six on a page: the third holds the last one alone.
        assert_eq!(recent_pages(13, 998.0), 3);
        assert_eq!((recent_pages(12, 998.0), recent_pages(6, 678.0), recent_pages(0, 998.0)), (2, 1, 1));
        assert_eq!([0, 1, 2].map(|at| can_step(at, 2)), [(false, true), (true, true), (true, false)]);
        assert_eq!(can_step(0, 0), (false, false), "one page: both arrows are faded");
    }

    #[test]
    fn a_card_gets_a_few_covers_one_for_each_thing() {
        let pairs = [("a", "1"), ("a", "2"), ("b", "3"), ("c", "4"), ("d", "5")];
        let dealt = deal_covers(pairs.into_iter(), 7, size::SHUFFLE_COVERS);
        assert_eq!(dealt.len(), size::SHUFFLE_COVERS);
        assert!(!dealt.contains(&"2".to_string()), "a second cover of the same thing");
        assert_eq!(dealt, deal_covers(pairs.into_iter(), 7, size::SHUFFLE_COVERS), "the same seed deals the same");
        assert_eq!(deal_covers(pairs[..2].iter().copied(), 7, size::SHUFFLE_COVERS), ["1"]);
    }

    #[test]
    fn the_row_starts_at_the_left_and_then_keeps_the_selected_item_in_the_middle() {
        let (view, large, gap) = (1000.0, 220.0, 16.0);
        let small = fit_small(view, large, gap, 140.0);
        // 3 on each side: 220 + 6 * small + 6 * gap = view
        assert!((large + 6.0 * small + 6.0 * gap - view).abs() < 0.01, "small = {small}");
        let l = carousel_layout_centred(9, 4.0, small, large, gap, view, 32.0);
        let (x, w) = l.boxes[4];
        assert!((x + w / 2.0 - l.left - view / 2.0).abs() < 0.01, "selected is centred");
        // The outer items touch the edges of the view.
        assert!((l.boxes[1].0 - l.left).abs() < 0.01);
        assert!((l.boxes[7].0 + l.boxes[7].1 - l.left - view).abs() < 0.01);
        // Still centred half way through a slide.
        let m = carousel_layout_centred(9, 4.5, small, large, gap, view, 32.0);
        let mid = |i: usize| m.boxes[i].0 + m.boxes[i].1 / 2.0;
        assert!(((mid(4) + mid(5)) / 2.0 - m.left - view / 2.0).abs() < 0.01);
        // At the start the first item stands on the left margin, and the row never scrolls back as it moves on.
        let start = carousel_layout_centred(9, 0.0, small, large, gap, view, 32.0);
        assert_eq!(start.boxes[0].0 - start.left, 32.0);
        let lefts: Vec<f32> = (0..=16).map(|p| carousel_layout_centred(9, p as f32 / 2.0, small, large, gap, view, 32.0).left).collect();
        assert!(lefts.windows(2).all(|w| w[0] <= w[1]), "{lefts:?}");
    }

    #[test]
    fn the_choice_picks_the_builder() {
        assert_eq!(HomeAlbums::default(), HomeAlbums::Classic);
        assert_eq!(HomeAlbums::Cards.look(5), AlbumsLook::Cards);
        assert_eq!(HomeAlbums::Classic.look(5), AlbumsLook::Classic);
        // Nothing played: the same line whichever look is chosen.
        assert_eq!((HomeAlbums::Cards.look(0), HomeAlbums::Classic.look(0)), (AlbumsLook::Empty, AlbumsLook::Empty));
        assert_eq!((HomeAlbums::Cards.name(), HomeAlbums::Classic.name()), ("Cards", "Classic"));
    }
}
