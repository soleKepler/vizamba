//! Reading the whole library from the server, ready to be stored.
//!
//! Every page that arrives is written to a stage file (`vizamba_storage::stage`) before the next is asked for, so a
//! sync that is stopped halfway (the window closed, the network gone, a server that is slow for hours) goes on from the
//! page it had reached the next time, and what has been read is not held in memory a second time. The library the user
//! sees is replaced only at the very end.

use std::collections::HashSet;
use std::future::Future;
use std::sync::OnceLock;
use std::time::Instant;

use futures_util::try_join;
use futures_util::stream::{self, FuturesOrdered, StreamExt, TryStreamExt};
use vizamba_storage::model::PlaylistContents;
use vizamba_storage::stage::SyncStage;
use vizamba_storage::SyncData;

use crate::subsonic::{AlbumListKind, Client, Error, Result};

const PAGE: u32 = 500;
/// How many pages are asked for at once: most of a sync is waiting for the server, and a small server is not to be crowded.
const PAGES_AT_ONCE: usize = 3;
/// How many playlists are asked for at once.
const PLAYLISTS_AT_ONCE: usize = 3;
/// The share of the whole line that the albums take; the songs, which are most of the work, take the rest.
const ALBUMS_SHARE: f32 = 0.1;

/// What a sync is doing now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Artists,
    Albums,
    Songs,
    /// Playlists and favourites, the last small step.
    Rest,
}

/// How far a sync is. The server cannot say how many songs it has (its paging has no total), so `total` is worked out
/// from what it did say: the artists' album counts, then the albums' song counts. It is a rough figure, never a promise.
#[derive(Debug, Clone, PartialEq)]
pub struct Progress {
    pub phase: Phase,
    /// How many of this phase's items have been read.
    pub done: u32,
    /// About how many there will be, when the server's own counts give one.
    pub total: Option<u32>,
    /// A sync that is going on from where an earlier one stopped.
    pub resumed: bool,
}

impl Progress {
    /// How much of the whole is done, 0 to 1, when it can be told.
    pub fn fraction(&self) -> Option<f32> {
        let part = |done: u32, total: Option<u32>| total.filter(|&t| t > 0).map(|t| (done as f32 / t as f32).clamp(0.0, 1.0));
        match self.phase {
            Phase::Artists => Some(0.0),
            Phase::Albums => part(self.done, self.total).map(|f| f * ALBUMS_SHARE),
            Phase::Songs => part(self.done, self.total).map(|f| ALBUMS_SHARE + f * (1.0 - ALBUMS_SHARE)),
            Phase::Rest => Some(1.0),
        }
    }

    /// The words, in English (the apps translate their own).
    pub fn words(&self) -> String {
        let of = |n: u32| match self.total {
            Some(t) if t >= n => format!(" of about {t}"),
            _ => String::new(),
        };
        match self.phase {
            Phase::Artists => "Reading artists…".into(),
            Phase::Albums => format!("Reading albums… {}{}", self.done, of(self.done)),
            Phase::Songs => format!("Reading songs… {}{}", self.done, of(self.done)),
            Phase::Rest => "Reading playlists and favourites…".into(),
        }
    }
}

/// What a finished read leaves besides the staged artists, albums and songs.
pub struct Fetched {
    /// How many songs were read (all of them, from the stage).
    pub songs: u32,
    pub playlists: Vec<PlaylistContents>,
    pub favourites: Vec<String>,
    /// When each part had been read, in milliseconds from the start: what a slow sync waited for.
    pub took: Vec<(&'static str, u128)>,
}

impl Fetched {
    /// Everything, in memory (for a caller that needs it whole).
    pub fn into_data(self, stage: &SyncStage) -> Result<SyncData> {
        let mut data = SyncData { playlists: self.playlists, favourites: self.favourites, artists: stage.artists().map_err(storage_error)?, ..Default::default() };
        stage
            .for_each_albums(|albums, created| {
                data.albums.extend(albums);
                data.album_created.extend(created);
                Ok(())
            })
            .map_err(storage_error)?;
        stage
            .for_each_songs(|songs| {
                data.songs.extend(songs);
                Ok(())
            })
            .map_err(storage_error)?;
        Ok(data)
    }
}

fn storage_error(e: vizamba_storage::Error) -> Error {
    Error::Storage(e.to_string())
}

/// Reads a list page by page from `at` to its end, and says where that is. The first page is asked for alone (or is `first`, when
/// it is here already); while the pages come whole, the next ones are already on their way. `keep` is given each page in its turn,
/// with the place it starts at, and says how many entries it had (0: nothing new, the list has ended).
///
/// The end is a page with nothing new, not a short one: a server may send fewer than it is asked for, and an entry that cannot be
/// read is left out of its page. (One that ignores the offset sends the same page again and again.) Only a short page that ends
/// where the list is said to end (`whole`) is believed. After another short page the ones on their way start at the wrong place,
/// so they are dropped and the next is asked for where the short one ended.
async fn read_pages<T, F: Future<Output = Result<T>>>(
    mut at: u32,
    mut first: Option<T>,
    whole: impl Fn() -> Option<u32>,
    told: impl Fn(u32),
    ask: impl Fn(u32) -> F,
    mut keep: impl FnMut(u32, T) -> Result<u32>,
) -> Result<u32> {
    let mut coming = FuturesOrdered::new();
    let (mut next, mut at_once) = (at, 1);
    loop {
        told(at);
        let page = if let Some(page) = first.take() {
            next = at + PAGE;
            page
        } else {
            while coming.len() < at_once {
                coming.push_back(ask(next));
                next += PAGE;
            }
            let Some(page) = coming.next().await else { return Ok(at) };
            page?
        };
        let read = keep(at, page)?;
        at += read;
        if read == 0 || (read < PAGE && whole() == Some(at)) {
            return Ok(at);
        }
        if read == PAGE {
            at_once = PAGES_AT_ONCE;
        } else {
            coming = FuturesOrdered::new();
            (next, at_once) = (at, 1);
        }
    }
}

/// What `part` gives, and when it was there.
async fn timed<T>(start: Instant, part: impl Future<Output = Result<T>>) -> Result<(T, u128)> {
    let got = part.await?;
    Ok((got, start.elapsed().as_millis()))
}

/// Read artists, albums, songs, playlists (with their songs) and favourites into `stage`, going on from what an earlier
/// stopped sync of `server` left there (see `SyncStage::begin`). `progress` is called as pages arrive.
pub async fn fetch_all(client: &Client, stage: &SyncStage, server: &str, now: i64, progress: impl Fn(Progress)) -> Result<Fetched> {
    let start = Instant::now();
    let resume = stage.begin(server, now).map_err(storage_error)?;
    let resumed = resume.is_partial();
    let say = |phase: Phase, done: u32, total: Option<u32>| progress(Progress { phase, done, total, resumed });

    // What does not need the other's answer is asked for side by side: with a small library a sync is nothing but waiting for
    // one answer after another.
    say(Phase::Artists, 0, None);
    client.warm().await?;
    let connected = start.elapsed().as_millis();
    let album_total = OnceLock::new();
    let artists = async {
        let artists = if resume.artists_done {
            stage.artists().map_err(storage_error)?
        } else {
            let artists = client.artists().await?;
            stage.put_artists(&artists).map_err(storage_error)?;
            artists
        };
        let _ = album_total.set(artists.iter().map(|a| a.album_count).try_fold(0u32, |sum, n| Some(sum.saturating_add(n?))));
        Ok::<_, Error>(())
    };
    let albums = async {
        if resume.albums_done {
            return Ok(());
        }
        let mut seen: HashSet<String> = HashSet::new();
        if resume.albums_next > 0 {
            stage
                .for_each_albums(|page, _| {
                    seen.extend(page.into_iter().map(|a| a.id));
                    Ok(())
                })
                .map_err(storage_error)?;
        }
        let total = || album_total.get().copied().flatten();
        let ask = |from| client.album_page(AlbumListKind::AlphabeticalByName, PAGE, from);
        read_pages(resume.albums_next, None, total, |read| say(Phase::Albums, read, total()), ask, |from, listed| {
            let page = listed.albums;
            let fresh = page.iter().filter(|a| seen.insert(a.id.clone())).count();
            if fresh > 0 {
                stage.put_albums(from, &page, &listed.created).map_err(storage_error)?;
            }
            Ok(if fresh == 0 { 0 } else { page.len() as u32 })
        })
        .await?;
        stage.mark_albums_done().map_err(storage_error)
    };
    let first_songs = async {
        if resume.songs_done {
            return Ok(None);
        }
        client.songs_page(resume.songs_next, PAGE).await.map(Some)
    };
    let playlists = async {
        let lists = client.playlists().await?.into_iter().map(|p| async move {
            let (playlist, entries) = client.playlist(&p.id).await?;
            Ok::<_, Error>(PlaylistContents { playlist, song_ids: entries.into_iter().map(|s| s.id).collect() })
        });
        stream::iter(lists).buffered(PLAYLISTS_AT_ONCE).try_collect::<Vec<_>>().await
    };
    let favourites = async { Ok(client.starred().await?.into_iter().map(|s| s.id).collect()) };
    let (artists, albums, first_songs, playlists, favourites) =
        try_join!(timed(start, artists), timed(start, albums), timed(start, first_songs), timed(start, playlists), timed(start, favourites))?;
    let mut took = vec![("connected", connected), ("artists", artists.1), ("albums", albums.1), ("first songs", first_songs.1), ("playlists", playlists.1), ("favourites", favourites.1)];
    let (first_songs, playlists, favourites) = (first_songs.0, playlists.0, favourites.0);
    // The songs the albums say they hold: the best guess of how many there will be.
    let mut song_total: Option<u32> = Some(0);
    stage
        .for_each_albums(|page, _| {
            song_total = song_total.zip(page.iter().map(|a| a.song_count).try_fold(0u32, |sum, n| Some(sum.saturating_add(n?)))).map(|(a, b)| a.saturating_add(b));
            Ok(())
        })
        .map_err(storage_error)?;

    let mut songs_read = resume.songs_next;
    if !resume.songs_done {
        let mut seen: HashSet<String> = HashSet::new();
        if songs_read > 0 {
            stage.for_each_songs(|page| {
            seen.extend(page.into_iter().map(|s| s.id));
            Ok(())
        }).map_err(storage_error)?;
        }
        songs_read = read_pages(songs_read, first_songs, || song_total, |read| say(Phase::Songs, read, song_total), |from| client.songs_page(from, PAGE), |from, page| {
            let fresh = page.iter().filter(|s| seen.insert(s.id.clone())).count();
            if fresh > 0 {
                stage.put_songs(from, &page).map_err(storage_error)?;
            }
            Ok(if fresh == 0 { 0 } else { page.len() as u32 })
        })
        .await?;
        stage.mark_songs_done().map_err(storage_error)?;
    }

    say(Phase::Rest, 0, None);
    took.push(("all songs", start.elapsed().as_millis()));
    Ok(Fetched { songs: songs_read, playlists, favourites, took })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_runs_from_albums_to_songs_to_the_end() {
        let p = |phase, done, total| Progress { phase, done, total, resumed: false }.fraction();
        assert_eq!(p(Phase::Artists, 0, None), Some(0.0));
        assert_eq!(p(Phase::Albums, 50, Some(100)), Some(0.05));
        assert_eq!(p(Phase::Songs, 0, Some(1000)), Some(ALBUMS_SHARE));
        assert!((p(Phase::Songs, 500, Some(1000)).unwrap() - 0.55).abs() < 1e-6);
        assert_eq!(p(Phase::Rest, 0, None), Some(1.0));
        // Without a total there is no honest fraction, and a count past a too-small total stays on the line.
        assert_eq!(p(Phase::Songs, 5, None), None);
        assert_eq!(p(Phase::Songs, 5000, Some(1000)), Some(1.0));
        assert_eq!(p(Phase::Songs, 5, Some(0)), None);
    }

    #[test]
    fn the_words_say_about_how_many() {
        let words = |phase, done, total| Progress { phase, done, total, resumed: false }.words();
        assert_eq!(words(Phase::Songs, 1500, Some(48_000)), "Reading songs… 1500 of about 48000");
        assert_eq!(words(Phase::Songs, 1500, None), "Reading songs… 1500");
        // A total smaller than what has been read is wrong: it is not shown.
        assert_eq!(words(Phase::Songs, 1500, Some(10)), "Reading songs… 1500");
    }
}
