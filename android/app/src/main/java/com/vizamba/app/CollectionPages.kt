package com.vizamba.app

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Composable
fun AlbumScreen(id: String, play: Play, open: (Page) -> Unit, back: () -> Unit) {
    val version = LocalMusic.version.intValue
    // The first answer says whether the album is there at all.
    val answer by androidx.compose.runtime.produceState<Result<Pair<Album, List<Song>>?>?>(null, id, version) { value = Result.success(withContext(Dispatchers.IO) { Library.album(id) }) }
    val data = answer?.getOrNull()
    FetchFirst(data?.second?.firstOrNull())
    val state = androidx.compose.foundation.lazy.rememberLazyListState()
    androidx.compose.runtime.CompositionLocalProvider(LocalSelectPool provides (data?.second?.map { it.ref() } ?: emptyList())) {
    val d = data
    if (d == null && answer != null) SeLazyColumn(Modifier.fillMaxSize()) {
        // (An album newer than this phone's copy of the library is not an album still arriving.)
        item { Header(tr("Album"), back) }
        item { Text(tr(if (isLocal(id)) "Its files are no longer in your music folder." else "This album isn't in your library yet."), style = Se.Body.copy(color = Se.Secondary), modifier = Modifier.padding(Se.m)) }
    } else {
        val album = d?.first
        val songs = d?.second.orEmpty()
        val head = HeadContent(
            "Album", album?.name ?: "", album?.artist ?: "", album?.artistId?.let { a -> { open(Page.ArtistPage(a)) } }, album?.year?.toString() ?: "",
            coverColour(album?.coverArt), picture = { HeadCover(album?.coverArt, animated = true) },
        ) { HeadPlay(songs, play) }
        CollectionPage(head, state, back) {
            if (album == null) items(6) { PlaceholderCard(number = true) } else {
                item { SectionHeader(songsLine(songs)) { if (!isLocal(album.id) && songs.isNotEmpty()) OfflineButton("album", album.id) } }
                itemsIndexed(songs, key = { _, s -> s.id }) { i, s -> SongCard(s, number = i + 1, pageArtist = album.artist) { play(songs, i) } }
            }
        }
    }
    }
}

/** Keep an album or playlist offline, or let it go: the ring shows where it is (not kept, waiting for Wi-Fi, arriving 3/12, on the phone). */
@Composable
private fun OfflineButton(kind: String, id: String) {
    val scope = rememberCoroutineScope()
    val kept = Offline.kept.value.firstOrNull { it.id == "$kind:$id" }
    val state = when {
        kept == null -> KeepState.None
        kept.ready >= kept.songs -> KeepState.Kept
        Offline.waitingForWifi(kept) -> KeepState.Waiting
        else -> KeepState.Loading
    }
    val label = when (state) {
        KeepState.None -> tr("Keep offline")
        KeepState.Kept -> tr("Let go of the offline copy")
        KeepState.Waiting -> tr("Waiting for Wi-Fi")
        KeepState.Loading -> trf("Downloading {0} of {1}", kept!!.ready, kept.songs)
    }
    Row(Modifier.height(Se.Target).clickable(onClickLabel = label) {
        scope.launch {
            val letGo = Offline.isKept("$kind:$id")
            val problem = Offline.toggle(kind, id)
            if (letGo && problem.isEmpty()) Say.it(tr("The offline copy was removed."), NoticeKind.Done, tr("Undo") to { Offline.keepAgain(kind, id) })
            else if (!Net.mayDownload() && Offline.isKept("$kind:$id")) Say.it(tr("Waiting for Wi-Fi to download it."))
        }
    }.semantics { contentDescription = label }.padding(horizontal = Se.s), verticalAlignment = Alignment.CenterVertically) {
        KeepRing(state, if (kept == null) 0f else (kept.ready + 0.5f * kept.busy) / kept.songs.coerceAtLeast(1))
        when (state) {
            KeepState.Loading -> Text("${kept!!.ready}/${kept.songs}", style = Se.Caption.copy(color = Se.Accent), modifier = Modifier.padding(start = Se.xs))
            KeepState.Waiting -> Text(tr("Waiting for Wi-Fi"), style = Se.Caption, modifier = Modifier.padding(start = Se.xs))
            else -> Unit
        }
    }
}

@Composable
fun ArtistScreen(id: String, play: Play, open: (Page) -> Unit, back: () -> Unit) {
    val scope = rememberCoroutineScope()
    val pageW = LocalPageW.current
    val tileW = (pageW * 0.38f).coerceIn(Se.Size.TileMin, tileMax())
    val artists by produceList(id) { listOfNotNull(Library.artist(id)) }
    val albums by produceList(id) { Library.artistAlbums(id) }
    val songs by produceList(id) { Library.artistSongs(id) }
    val context = LocalContext.current
    val plays by androidx.compose.runtime.produceState(emptyMap<String, Int>(), id) { value = withContext(Dispatchers.IO) { PlayStats.top(context, Int.MAX_VALUE).toMap() } }
    var allSongs by androidx.compose.runtime.saveable.rememberSaveable(id) { mutableStateOf(false) }
    // Asked here and not inside the list, which builds its rows anew every time they scroll back into view.
    val large = artistBackdrop(id)
    val face = artistFace(id)
    val artist = artists.firstOrNull()
    // Until it is known whether there is a large picture the head has its shape already, so the small one never shows first.
    val head = HeadContent(
        "Artist", artist?.name ?: "", listOf(count(albums.size, "album"), count(songs.size, "song")).joinToString(" · "),
        colour = faceColour(large?.picture ?: face), picture = { Face(large?.picture ?: face, Modifier) },
        wide = if (large == null || large.picture != null) { -> Face(large?.picture, Modifier) } else null,
    ) { HeadPlay(songs, play) }
    CollectionPage(head, androidx.compose.foundation.lazy.rememberLazyListState(), back) {
        if (songs.isNotEmpty()) {
            // The top five are the ones played most on this phone, then the server's order; "Show all" keeps the server's order.
            val ordered = if (allSongs) songs else songs.sortedByDescending { plays[it.id] ?: 0 }
            val shown = if (allSongs) ordered else ordered.take(5)
            item { SectionHeader(tr(if (!allSongs && shown.any { (plays[it.id] ?: 0) > 0 }) "Top songs" else "Songs")) { if (songs.size > 5) { if (allSongs) WordsButton(tr("Show fewer"), small = true) { allSongs = false } else ShowAllButton { allSongs = true } } } }
            itemsIndexed(shown, key = { _, s -> "s" + s.id }) { i, s -> Box(rowMotion()) { SongCard(s, pageArtist = artist?.name) { play(ordered, i) } } }
        }
        if (albums.isNotEmpty()) {
            item { Spacer(Modifier.height(Se.m)) }
            item { SectionHeader(tr("Albums")) }
            item { Carousel(tileW) { items(albums, key = { "b" + it.id }) { a -> Tile(a.id, a.name, a.year?.toString() ?: "", coverOf(a.coverArt, COVER_PX), tileW, item = a.ref()) { open(Page.AlbumPage(a.id)) } } } }
        }
        if (albums.isEmpty() && songs.isEmpty() && artist != null) item { EmptyState(Ph.VINYL_RECORD, tr("Nothing here yet"), tr("This artist has no albums or songs in your library.")) }
        item { Spacer(Modifier.height(Se.m)); AboutArtist(id) }
    }
}

@Composable
fun PlaylistScreen(id: String, play: Play, open: (Page) -> Unit, back: () -> Unit) {
    // A playlist kept on this phone can lose songs and be deleted; a server's is only played here.
    val local = isLocal(id)
    val version = LocalMusic.version.intValue to Mixes.changed.intValue
    val songs by produceList(id to version) { Library.playlistSongs(id) }
    FetchFirst(songs.firstOrNull())
    // Null until the library has answered, so a list on its way is never called gone.
    val answer by androidx.compose.runtime.produceState<List<Playlist>?>(null, id to version) { value = withContext(Dispatchers.IO) { Library.playlists().filter { it.id == id } } }
    val list = answer.orEmpty()
    var deleting by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val menu = LocalSongMenu.current
    val listMenu = LocalListMenu.current
    val songMenu: (Song) -> Unit = if (local) { song -> listMenu(song, id) } else menu
    androidx.compose.runtime.CompositionLocalProvider(LocalSongMenu provides songMenu, LocalSelectPool provides songs.map { it.ref() }) {
        val state = androidx.compose.foundation.lazy.rememberLazyListState()
        val playlist = list.firstOrNull()
        val mix = isMix(playlist?.comment)
        // Deleted elsewhere, or today's mix after sharing was switched off: said, never an empty page with no name.
        if (answer?.isEmpty() == true) SeLazyColumn(Modifier.fillMaxSize()) {
            item { Header(tr("Playlist"), back) }
            item { Text(tr("This playlist is gone."), style = Se.Body.copy(color = Se.Secondary), modifier = Modifier.padding(Se.m)) }
        } else {
            val head = HeadContent("Playlist", playlist?.name ?: "", colour = coverColour(playlist?.coverArt), picture = { HeadCover(playlist?.coverArt, Ph.PLAYLIST) }) { HeadPlay(songs, play) }
            CollectionPage(head, state, back) {
                // Worked out in here, where the songs are read: the list can hear of new songs before the page is composed again.
                val all = songs
                val rows = occurrenceKeys(all.map { it.id })
                item {
                    SectionHeader(songsLine(songs)) {
                        // A mix is renewed every day, so there is nothing of it to keep offline; it renews by itself until it is kept.
                        if (mix) WordsButton(tr("Keep"), enabled = songs.isNotEmpty() && !Mixes.keeping.value, small = true) { Mixes.keep(id) { open(Page.PlaylistPage(it)) } }
                        else {
                            if (!local) OfflineButton("playlist", id)
                            // Every playlist but a mix can be deleted (a server's too).
                            IconButton(Ph.TRASH, tr("Delete playlist"), Se.Secondary) { deleting = true }
                        }
                    }
                    if (mix || playlist?.smart == true) Text(
                        if (mix) tr("Renews every day.") + " " + tr("Songs added to this list are replaced. Keep saves a copy.") else tr("Updates itself."),
                        style = Se.Caption, modifier = Modifier.padding(start = Se.m, end = Se.m, bottom = Se.s),
                    )
                }
                // (A playlist may hold a song twice: each time has its own key, which stays with it when a row above goes.)
                itemsIndexed(all, key = { i, _ -> rows[i] }) { i, s -> Box(rowMotion()) { SongCard(s) { play(songs, i) } } }
            }
        }
    }
    if (deleting) ConfirmDialog(tr("Delete playlist"), trf("Delete “{0}”? The songs stay in your library; the playlist cannot be brought back.", list.firstOrNull()?.name ?: ""), "Delete", { deleting = false }) {
        deleting = false
        scope.launch {
            val problem = withContext(Dispatchers.IO) { Library.deletePlaylist(id) }.problem
            if (problem == null) { LocalMusic.version.intValue++; Say.it(tr("Playlist deleted."), NoticeKind.Done); back() } else Say.it(tr(problem), NoticeKind.Problem)
        }
    }
}

@Composable
fun FavouritesScreen(play: Play, browse: () -> Unit, back: () -> Unit) {
    val songs by produceList(Favourites.count()) { Favourites.songs() }
    androidx.compose.runtime.CompositionLocalProvider(LocalSelectPool provides songs.map { it.ref() }) {
    val head = HeadContent(
        "Playlist", tr("Favourites"), colour = Se.Accent,
        picture = { Box(Modifier.background(Se.Field).accentWash(), contentAlignment = Alignment.Center) { Icon(Ph.STAR, Se.Accent, Se.Size.GlyphEmpty) } },
    ) { HeadPlay(songs, play) }
    CollectionPage(head, androidx.compose.foundation.lazy.rememberLazyListState(), back) {
        if (songs.isEmpty()) item { EmptyState(Ph.STAR, tr("No favourites yet"), tr("Songs you star appear here."), tr("Browse songs") to browse) }
        else item { SectionHeader(songsLine(songs)) }
        itemsIndexed(songs, key = { _, s -> s.id }) { i, s -> Box(rowMotion()) { SongCard(s) { play(songs, i) } } }
    }
    }
}
