package com.vizamba.app

import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.aspectRatio
import kotlinx.coroutines.launch
import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

/** The result that stands above the others: the one whose name begins with what was typed. */
sealed class Best {
    data class OfArtist(val artist: Artist) : Best()
    data class OfAlbum(val album: Album) : Best()
    data class OfSong(val song: Song) : Best()
}

/** An artist goes before an album and an album before a song; of the same kind the one with exactly that name, else the first found. */
fun bestMatch(query: String, r: SearchResults): Best? {
    val typed = fold(query.trim())
    if (typed.isEmpty()) return null
    fun <T> pick(all: List<T>, name: (T) -> String): T? = all.firstOrNull { fold(name(it)) == typed } ?: all.firstOrNull { fold(name(it)).startsWith(typed) }
    return pick(r.artists) { it.name }?.let { Best.OfArtist(it) } ?: pick(r.albums) { it.name }?.let { Best.OfAlbum(it) } ?: pick(r.songs) { it.title }?.let { Best.OfSong(it) }
}

/** The songs under a best match: without the song that stands in it. */
fun songsUnder(best: Best?, songs: List<Song>): List<Song> = if (best is Best.OfSong) songs.filter { it.id != best.song.id } else songs

private val SEARCH_TABS = listOf(Ph.SEARCH to "All", Ph.MUSIC_NOTES to "Songs", Ph.VINYL_RECORD to "Albums", Ph.MICROPHONE_STAGE to "Artists", Ph.QUOTES to "Lyrics")

@Composable
fun SearchScreen(refresh: Int, open: (Page) -> Unit, play: Play) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var query by androidx.compose.runtime.saveable.rememberSaveable { mutableStateOf("") }
    var tab by androidx.compose.runtime.saveable.rememberSaveable { mutableIntStateOf(0) }
    var results by remember { mutableStateOf(SearchResults(emptyList(), emptyList(), emptyList())) }
    var lyrics by remember { mutableStateOf(emptyList<LyricHit>()) }
    // The search the results belong to.
    var answered by remember { mutableStateOf("") }
    LaunchedEffect(query) {
        delay(150)
        // Put in only once back here: a search that a newer letter has overtaken stops before it can show.
        val (found, inLyrics) = withContext(Dispatchers.IO) {
            if (query.isBlank()) SearchResults(emptyList(), emptyList(), emptyList()) to emptyList<LyricHit>()
            else Library.search(query) to Library.lyricsSearch(query)
        }
        results = found
        lyrics = inLyrics
        answered = query
    }
    // The lyrics keep arriving while the page is open: while there is no lyric match yet, look again now and then, so a search made
    // early finds one later (a list that is already there is left alone, so rows do not move under a finger).
    LaunchedEffect(query) {
        while (query.isNotBlank()) {
            delay(5_000)
            if (lyrics.isEmpty()) lyrics = withContext(Dispatchers.IO) { Library.lyricsSearch(query) }
        }
    }
    val controller = LocalPlayerController.current
    // Every result that is opened or played is remembered as what it is.
    val seeArtist: (Artist) -> Unit = { Recents.add(context, it.recent()); open(Page.ArtistPage(it.id)) }
    val seeAlbum: (Album) -> Unit = { Recents.add(context, it.recent()); open(Page.AlbumPage(it.id)) }
    val playing: Play = { songs, i -> Recents.add(context, songs[i].recent()); play(songs, i) }
    Column(Modifier.fillMaxSize()) {
        Header(tr("Search"))
        val focus = remember { androidx.compose.ui.focus.FocusRequester() }
        val keyboard = androidx.compose.ui.platform.LocalSoftwareKeyboardController.current
        val firstTick = remember { SearchFocus.tick.intValue }
        LaunchedEffect(SearchFocus.tick.intValue) {
            if (SearchFocus.tick.intValue != firstTick) { runCatching { focus.requestFocus() }; keyboard?.show() }
        }
        Box(Modifier.padding(horizontal = Se.m)) { Field("", query, KeyboardType.Text, placeholder = tr("Artists, albums, songs, lyrics"), leading = Ph.SEARCH, onClear = { query = "" }, focus = focus) { query = it } }
        val found = results.artists.isNotEmpty() || results.albums.isNotEmpty() || results.songs.isNotEmpty() || lyrics.isNotEmpty()
        if (query.isBlank()) SearchHome({ q -> query = q }, open, play)
        // Until the answer is in, nothing is said (a "Nothing found" still standing from the search before stays).
        else if (!found) { if (answered.isNotBlank()) EmptyState(Ph.SEARCH, tr("Nothing found"), tr("Try fewer words, or a line from the song's lyrics."), tr("Clear search") to { query = "" }) }
        else {
            Spacer(Modifier.height(Se.xs))
            TabStrip(SEARCH_TABS.map { (g, n) -> g to tr(n) }, tab) { tab = it }
            val columns = coverColumns()
            val gridW = tileWidth(columns)
            val wideW = tileWidth(2)
            val best = remember(results, answered) { bestMatch(answered, results) }
            SeLazyColumn(Modifier.arriving(tab), contentPadding = androidx.compose.foundation.layout.PaddingValues(top = Se.s, bottom = Se.Size.ListEnd)) {
                fun more(kind: Int, shown: Int, all: Int): @Composable androidx.compose.foundation.layout.RowScope.() -> Unit = { if (tab == 0 && all > shown) ShowAllButton { tab = kind } }
                val all = tab == 0
                if (all && best != null) item(key = "best") { BestCard(best, { seeArtist(it) }, { seeAlbum(it) }, { playing(listOf(it), 0) }) }
                val listed = if (all) songsUnder(best, results.songs) else results.songs
                if ((all || tab == 1) && listed.isNotEmpty()) {
                    val songs = if (all) listed.take(3) else listed
                    if (all) item { SectionHeader(tr("Songs"), more(1, songs.size, listed.size)) }
                    itemsIndexed(songs, key = { _, s -> "s" + s.id }) { i, s -> SongCard(s) { playing(listed, i) } }
                }
                if ((all || tab == 2) && results.albums.isNotEmpty()) {
                    val albums = if (all) results.albums.take(12) else results.albums
                    if (all) item { SectionHeader(tr("Albums"), more(2, albums.size, results.albums.size)) }
                    if (all) item { Carousel(Se.Size.HomeBeside) { items(albums, key = { "b" + it.id }) { a -> Tile(a.id, a.name, a.artist, coverOf(a.coverArt, COVER_PX), Se.Size.HomeBeside, item = a.ref()) { seeAlbum(a) } } } }
                    else tileRows(albums, columns, gridW) { a, w -> Tile(a.id, a.name, a.artist, coverOf(a.coverArt, COVER_PX), w, item = a.ref()) { seeAlbum(a) } }
                }
                if ((all || tab == 3) && results.artists.isNotEmpty()) {
                    val artists = if (all) results.artists.take(12) else results.artists
                    if (all) item { SectionHeader(tr("Artists"), more(3, artists.size, results.artists.size)) }
                    if (all) item { Carousel(Se.Size.HomeWide) { items(artists, key = { "a" + it.id }) { a -> WidePicture(a.id, a.name, count(a.albums, "album"), Modifier.width(Se.Size.HomeWide).aspectRatio(Se.Size.WideShape), item = a.ref()) { seeArtist(a) } } } }
                    else tileRows(artists, 2, wideW) { a, w -> WidePicture(a.id, a.name, count(a.albums, "album"), Modifier.width(w).aspectRatio(Se.Size.WideShape), item = a.ref()) { seeArtist(a) } }
                }
                if ((all || tab == 4) && lyrics.isNotEmpty()) {
                    val hits = if (all) lyrics.take(3) else lyrics
                    if (all) item { SectionHeader(tr("Lyrics"), more(4, hits.size, lyrics.size)) }
                    items(hits, key = { "l" + it.song.id }) { h ->
                        LyricRow(h, query) {
                            // The song starts a few seconds before the line, when the lyrics have times.
                            Recents.add(context, h.song.recent())
                            controller?.let { playQueue(it, listOf(h.song), 0, ((h.startMs ?: 0) - 3000).coerceAtLeast(0)) }
                        }
                    }
                }
                // A kind with no match says so under its tab.
                val none = when (tab) { 1 -> results.songs.isEmpty(); 2 -> results.albums.isEmpty(); 3 -> results.artists.isEmpty(); 4 -> lyrics.isEmpty(); else -> false }
                if (none) item { EmptyState(SEARCH_TABS[tab].first, tr("Nothing found"), tr("Try fewer words, or a line from the song's lyrics."), tr("Clear search") to { query = "" }, compact = true) }
                if (tab == 4 && lyrics.isEmpty()) item { LyricsHint() }
                if (all && lyrics.isEmpty()) item { LyricsHint() }
            }
        }
    }
}

@Composable
private fun LyricsHint() {
    val status by androidx.compose.runtime.produceState<LyricsStatus?>(null) { value = withContext(Dispatchers.IO) { Library.lyricsStatus() } }
    val s = status ?: return
    val words = when {
        !Settings.lyricsSearch.value -> tr("Lyrics are not gathered. Switch it on in Settings to search them.")
        s.asked < s.total -> trf("Lyrics are still being gathered: {0} of {1} songs.", s.asked, s.total)
        else -> return
    }
    Text(words, style = Se.Caption, modifier = Modifier.padding(horizontal = Se.m, vertical = Se.s))
}

/** A song whose lyrics hold the search: its cover and name, and the line with the words in the accent, between the lines around it. */
@Composable
private fun LyricRow(hit: LyricHit, query: String, onClick: () -> Unit) {
    val marked = remember(hit.text, query) {
        androidx.compose.ui.text.buildAnnotatedString {
            val words = (listOf(query.trim()) + query.trim().split(' ')).filter { it.isNotEmpty() }
            val at = BooleanArray(hit.text.length)
            // The whole phrase first; the words only where the phrase is not found.
            for (w in words) { var i = hit.text.indexOf(w, ignoreCase = true); while (i >= 0) { for (k in i until i + w.length) at[k] = true; i = hit.text.indexOf(w, i + w.length, ignoreCase = true) } }
            hit.text.forEachIndexed { k, c -> if (at[k]) withStyle(androidx.compose.ui.text.SpanStyle(color = Se.Accent, fontWeight = androidx.compose.ui.text.font.FontWeight.Bold)) { append(c) } else append(c) }
        }
    }
    Row(Modifier.fillMaxWidth().padding(start = Se.m, end = Se.m, bottom = Se.xs).songCard().clickable(onClick = onClick).padding(horizontal = Se.s - Se.Size.Rail, vertical = Se.s), verticalAlignment = Alignment.Top) {
        Cover(coverOf(hit.song.coverArt, COVER_PX), Se.Size.RowArt)
        Column(Modifier.weight(1f).padding(start = Se.s)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(hit.song.title, style = Se.Body.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.Bold), maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                if (hit.matches > 1) Text(trf("{0} matches", hit.matches), style = Se.Caption.copy(color = Se.Accent), modifier = Modifier.padding(start = Se.xs))
            }
            Text(hit.song.artist, style = Se.Caption, maxLines = 1, overflow = TextOverflow.Ellipsis)
            // The room parts the song from its words, so the title and the line that matched are never taken for each other.
            Spacer(Modifier.height(Se.s))
            if (hit.before.isNotBlank()) Text(hit.before, style = Se.Caption.copy(color = Se.Muted), maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(marked, style = Se.Body, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (hit.after.isNotBlank()) Text(hit.after, style = Se.Caption.copy(color = Se.Muted), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** The best match: its picture and its name in a box of its colour, with Play. A press on it opens it (a song plays). */
@Composable
private fun BestCard(best: Best, artist: (Artist) -> Unit, album: (Album) -> Unit, song: (Song) -> Unit) {
    val controller = LocalPlayerController.current
    val scope = rememberCoroutineScope()
    val found = when (best) { is Best.OfArtist -> best.artist.recent(); is Best.OfAlbum -> best.album.recent(); is Best.OfSong -> best.song.recent() }
    val item = when (best) { is Best.OfArtist -> best.artist.ref(); is Best.OfAlbum -> best.album.ref(); is Best.OfSong -> best.song.ref() }
    val press = { when (best) { is Best.OfArtist -> artist(best.artist); is Best.OfAlbum -> album(best.album); is Best.OfSong -> song(best.song) } }
    val face = if (best is Best.OfArtist) artistFace(best.artist.id) else null
    val colour = if (best is Best.OfArtist) faceColour(face) else coverColour(found.cover)
    val shape = coverShape(Se.Size.CoverLarge)
    PictureAndBox(Se.Size.SmallCard, Modifier.padding(start = Se.m, end = Se.m, bottom = Se.xs).clip(shape).pressItem(item, press), {
        if (best is Best.OfArtist) Face(face, Modifier.fillMaxSize(), Se.Size.IconL) else Cover(coverOf(found.cover, COVER_PX), Se.Size.SmallCard, fill = true, shape = androidx.compose.ui.graphics.RectangleShape)
    }) {
        NameBox(found.name, found.words(), colour, lines = 2, lineStyle = Se.Caption.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.Bold)) {
            IconButton(Ph.PLAY, tr("Play"), size = Se.xl) { if (best is Best.OfSong) song(best.song) else { Recents.add(VizambaApp.app, found); scope.launch { ItemActions.play(controller, listOf(item)) } } }
        }
    }
}

/** The Search page before anything is typed: what was found lately, each as what it is. */
@Composable
private fun SearchHome(fill: (String) -> Unit, open: (Page) -> Unit, play: Play) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val list = Recents.list.toList()
    if (list.isEmpty()) return EmptyState(Ph.SEARCH, tr("Search your library"), tr("What you open or play from a search is kept here."), compact = true)
    SeLazyColumn(contentPadding = androidx.compose.foundation.layout.PaddingValues(top = Se.s, bottom = Se.Size.ListEnd)) {
        item(key = "title") { SectionHeader(tr("Recent searches")) { QuietButton(tr("Clear")) { Recents.clear(context) } } }
        items(list, key = { "${it.kind}:${it.id}:${it.name}" }) { r ->
            Box(rowMotion()) {
                FoundCard(r, { Recents.remove(context, r) }) {
                    when (r.kind) {
                        null -> fill(r.name)
                        ItemKind.Album -> open(Page.AlbumPage(r.id))
                        ItemKind.Artist -> open(Page.ArtistPage(r.id))
                        ItemKind.Playlist -> open(Page.PlaylistPage(r.id))
                        // A song that has left the library is searched for again.
                        ItemKind.Song -> scope.launch { withContext(Dispatchers.IO) { Library.song(r.id) }?.let { play(listOf(it), 0) } ?: fill(r.name) }
                    }
                }
            }
        }
    }
}

@Composable
private fun FoundCard(r: Recent, remove: () -> Unit, press: () -> Unit) {
    val glyph = when (r.kind) { null -> Ph.SEARCH; ItemKind.Playlist -> Ph.PLAYLIST; ItemKind.Artist -> Ph.USER; else -> Ph.MUSIC_NOTES }
    SmallCard(r.id, r.name, r.words(), coverOf(r.cover, COVER_PX), Modifier.fillMaxWidth().padding(start = Se.m, end = Se.m, bottom = Se.xs), glyph, artist = r.id.takeIf { r.kind == ItemKind.Artist }, end = {
        IconButton(Ph.X, trf("Remove {0}", r.name), Se.Secondary, onClick = remove)
    }, onClick = press)
}
