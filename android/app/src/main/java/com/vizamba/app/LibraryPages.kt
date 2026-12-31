package com.vizamba.app

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The page of one kind of thing in the Library (`LibraryTabs`): how many there are, then all of them. */
@Composable
fun KindScreen(refresh: Int, tab: Int, back: (() -> Unit)?, open: (Page) -> Unit, play: Play) {
    val scope = rememberCoroutineScope()
    val counts by androidx.compose.runtime.produceState<Counts?>(null, refresh) { value = withContext(Dispatchers.IO) { Library.counts() } }
    Column(Modifier.fillMaxSize()) {
        Header(tr(LibraryTabs.of(tab).name), back)
        val c = counts
        // A kind with nothing in it says so (Playlists always has Favourites; Local and Radio say it themselves).
        val nothing = c != null && when (tab) { 0 -> c.artists == 0; 1 -> c.albums == 0; 2 -> c.songs == 0; else -> false }
        if (nothing) {
            if (c?.songs == 0) EmptyState(Ph.MUSIC_NOTES, tr("No music yet"), tr("Your library is empty. Connect a server in Settings, or play music files from Library > Local."), tr("Settings") to { open(Page.Settings) })
            else if (tab == 0) EmptyState(Ph.MICROPHONE_STAGE, tr("No artists yet"), tr("Songs without an artist or album tag are listed under Songs."))
            else EmptyState(Ph.VINYL_RECORD, tr("No albums yet"), tr("Songs without an artist or album tag are listed under Songs."))
        } else when (tab) {
            0 -> PagedGrid(refresh, c?.artists ?: 0, count(c?.artists ?: 0, "artist"), if (LocalPageW.current >= Bp.Rail) 3 else 2, Se.Size.WideShape, { o, n -> Library.artists(o.toLong(), n.toLong()) }) { a, w ->
                WidePicture(a.id, a.name, count(a.albums, "album"), Modifier.width(w).aspectRatio(Se.Size.WideShape), item = a.ref()) { open(Page.ArtistPage(a.id)) }
            }
            1 -> PagedGrid(refresh, c?.albums ?: 0, count(c?.albums ?: 0, "album"), coverColumns(), 1f, { o, n -> Library.albums(o.toLong(), n.toLong()) }) { a, w -> Tile(a.id, a.name, a.artist, coverOf(a.coverArt, COVER_PX), w, item = a.ref()) { open(Page.AlbumPage(a.id)) } }
            2 -> PagedList(refresh, c?.songs ?: 0, count(c?.songs ?: 0, "song"), { o, n -> Library.songs(o.toLong(), n.toLong()) }) { i, s ->
                if (s == null) PlaceholderCard() else SongCard(s) {
                    // The queue is this song and the ones after it in the list (up to 200).
                    scope.launch { play(withContext(Dispatchers.IO) { Library.songs(i.toLong(), 200) }, 0) }
                }
            }
            4 -> LocalScreen()
            RADIO -> RadioScreen()
            else -> {
                val l by produceList(refresh to Mixes.changed.intValue) { Library.playlists() }
                androidx.compose.runtime.CompositionLocalProvider(LocalSelectPool provides l.map { it.ref() }) {
                    TileGrid(coverColumns(), count(l.size, "playlist")) { w ->
                        item(key = "fav") { Tile(null, tr("Favourites"), count(Favourites.count(), "song"), null, w, Ph.STAR, ink = Se.Accent) { open(Page.Favourites) } }
                        items(l.size, key = { l[it].id }) { i -> val p = l[i]; Tile(p.id, p.name, count(p.songs, "song"), coverOf(p.coverArt, COVER_PX), w, Ph.PLAYLIST, item = p.ref(), smart = p.smart) { open(Page.PlaylistPage(p.id)) } }
                    }
                }
            }
        }
    }
}

private const val PAGE = 100

/**
 * A long list that asks for its rows a hundred at a time, as they come into view: a library of tens of thousands of songs opens at
 * once instead of being read and parsed whole first.
 */
@Composable
private fun <T> PagedList(refresh: Int, total: Int, title: String, fetch: (Int, Int) -> List<T>, row: @Composable (Int, T?) -> Unit) {
    val pages = remember(refresh, total) { androidx.compose.runtime.mutableStateMapOf<Int, List<T>>() }
    SeLazyColumn(Modifier.fillMaxSize(), contentPadding = androidx.compose.foundation.layout.PaddingValues(bottom = Se.Size.ListEnd)) {
        if (total > 0) item(key = "title") { SectionHeader(title) }
        items(total, key = { it }) { index ->
            val page = index / PAGE
            val item = pages[page]?.getOrNull(index % PAGE)
            // (The next page is read halfway through this one, so a list that is flung does not run into empty rows.)
            val ahead = (index + PAGE / 2) / PAGE
            if (item == null || ahead * PAGE < total && !pages.containsKey(ahead)) LaunchedEffect(page, ahead) {
                for (n in page..ahead) if (n * PAGE < total && !pages.containsKey(n)) pages[n] = withContext(Dispatchers.IO) { fetch(n * PAGE, PAGE) }
            }
            row(index, item)
        }
    }
}

/** [TileGrid] that asks for its tiles a hundred at a time, as [PagedList] does for rows. */
@Composable
private fun <T> PagedGrid(refresh: Int, total: Int, title: String, columns: Int, shape: Float, fetch: (Int, Int) -> List<T>, tile: @Composable (T, androidx.compose.ui.unit.Dp) -> Unit) {
    val pages = remember(refresh, total) { androidx.compose.runtime.mutableStateMapOf<Int, List<T>>() }
    TileGrid(columns, title.takeIf { total > 0 }, if (shape == 1f) Se.m else Se.s) { width ->
        items(total, key = { it }) { index ->
            val page = index / PAGE
            val item = pages[page]?.getOrNull(index % PAGE)
            // (The next page is read halfway through this one, so a list that is flung does not run into empty rows.)
            val ahead = (index + PAGE / 2) / PAGE
            if (item == null || ahead * PAGE < total && !pages.containsKey(ahead)) LaunchedEffect(page, ahead) {
                for (n in page..ahead) if (n * PAGE < total && !pages.containsKey(n)) pages[n] = withContext(Dispatchers.IO) { fetch(n * PAGE, PAGE) }
            }
            if (item == null) {
                Box(Modifier.width(width).aspectRatio(shape).clip(coverShape(width)).shimmer())
            } else tile(item, width)
        }
    }
}
