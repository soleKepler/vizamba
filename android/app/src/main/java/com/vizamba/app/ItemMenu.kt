package com.vizamba.app

import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.media3.session.MediaController
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The list a thing is in, when the whole list is known: what "select all" picks. Provided by a page that holds its list. */
val LocalSelectPool = compositionLocalOf<List<ItemRef>> { emptyList() }

/** The sheet that shows for an album, a playlist or an artist (a long press on its tile or row). */
object ItemMenu {
    val open = mutableStateOf<ItemRef?>(null)
}

/** Selection mode: what is picked, and the questions that its buttons ask. */
object Selection {
    val state = mutableStateOf(SelectionState())
    val active: Boolean get() = state.value.active

    /** The pool of the list whose item opened a menu, so that "Select" there knows what "select all" means. */
    var menuPool: List<ItemRef> = emptyList()

    /** Songs waiting for a playlist to go on (the sheet of playlists), and the name they are asked for under. */
    val adding = mutableStateOf<Pair<List<Song>, String>?>(null)
    /** Playlists waiting for a yes before they are deleted. */
    val deleting = mutableStateOf<List<ItemRef>?>(null)

    fun has(ref: ItemRef) = state.value.has(ref)
    fun begin(first: ItemRef, pool: List<ItemRef> = menuPool) { state.value = SelectionState().begin(first, pool) }
    fun toggle(ref: ItemRef) { state.value = state.value.toggle(ref) }
    fun selectAll() { state.value = state.value.selectAll() }
    fun clear() { state.value = SelectionState() }
}

/** What happens to the songs of things: played, queued, favourited, kept, deleted. */
object ItemActions {
    /** The songs of these things in order (a song is itself; an album, a playlist and an artist hold theirs). Blocks: IO. */
    suspend fun songsOf(items: List<ItemRef>): List<Song> = withContext(Dispatchers.IO) {
        items.flatMap { ref ->
            when (ref.kind) {
                ItemKind.Song -> listOfNotNull(ref.song)
                ItemKind.Album -> Library.album(ref.id)?.second.orEmpty()
                ItemKind.Playlist -> Library.playlistSongs(ref.id)
                ItemKind.Artist -> Library.artistSongs(ref.id)
            }
        }
    }

    private fun nothing() = Say.it(tr("There are no songs to play there."))

    suspend fun play(controller: MediaController?, items: List<ItemRef>, shuffle: Boolean = false) {
        if (controller == null || DjLock.refuse()) return
        val songs = songsOf(items)
        if (songs.isEmpty()) nothing() else playQueue(controller, if (shuffle) songs.shuffled() else songs, 0)
    }

    suspend fun playNext(controller: MediaController?, items: List<ItemRef>) {
        if (controller == null || DjLock.refuse()) return
        val songs = songsOf(items)
        if (songs.isEmpty()) return nothing()
        controller.addMediaItems(if (controller.mediaItemCount == 0) 0 else controller.currentMediaItemIndex + 1, songs.map(::mediaItemOf))
        if (controller.mediaItemCount == songs.size) { controller.prepare(); controller.play() }
        Say.it(tr("Playing next"), NoticeKind.Done)
    }

    suspend fun enqueue(controller: MediaController?, items: List<ItemRef>) {
        if (controller == null || DjLock.refuse()) return
        val songs = songsOf(items)
        if (songs.isEmpty()) return nothing()
        controller.addMediaItems(songs.map(::mediaItemOf))
        if (controller.mediaItemCount == songs.size) { controller.prepare(); controller.play() }
        Say.it(tr("Added to the queue"), NoticeKind.Done)
    }

    /** Stars them all; when every one is a favourite already, takes the star off them all. */
    suspend fun favourite(items: List<ItemRef>) {
        val ids = items.filter { it.kind == ItemKind.Song }.map { it.id }
        val off = ids.isNotEmpty() && ids.all { Favourites.has(it) }
        for (id in ids) if (Favourites.has(id) == off) Favourites.toggle(id).takeIf { it.isNotEmpty() }?.let { Say.it(it, NoticeKind.Problem) }
    }

    /** Keeps what a server holds offline; when all of it is kept already, lets go of it (with Undo). */
    suspend fun keep(items: List<ItemRef>) {
        val servers = items.filter { !it.local && it.offlineKind != null }
        val letGo = keepMeansLetGo(servers) { Offline.isKept(it) }
        for (ref in servers) {
            val kind = ref.offlineKind ?: continue
            if (Offline.isKept("$kind:${ref.id}") == letGo) {
                val problem = Offline.toggle(kind, ref.id)
                if (problem.isNotEmpty()) { Say.it(problem, NoticeKind.Problem); return }
            }
        }
        if (letGo) Say.it(tr("The offline copy was removed."), NoticeKind.Done, tr("Undo") to { servers.forEach { r -> r.offlineKind?.let { Offline.keepAgain(it, r.id) } } })
        else if (!Net.mayDownload()) Say.it(tr("Waiting for Wi-Fi to download it."))
    }

    /** Deletes playlists (a server's and the phone's); says how it went. */
    suspend fun deletePlaylists(items: List<ItemRef>): Boolean {
        var problem: String? = null
        var done = 0
        for (ref in items.filter { it.kind == ItemKind.Playlist && !it.mix }) {
            val change = withContext(Dispatchers.IO) { Library.deletePlaylist(ref.id) }
            if (change.problem == null) done++ else problem = change.problem
        }
        if (done > 0) { LocalMusic.version.intValue++; Mixes.changed.intValue++ }
        when {
            problem != null -> Say.it(tr(problem), NoticeKind.Problem)
            done == 1 -> Say.it(tr("Playlist deleted."), NoticeKind.Done)
            done > 1 -> Say.it(tr("Playlists deleted."), NoticeKind.Done)
        }
        return problem == null
    }
}

/** The mark that says a tile or a row is picked: a soft square, the accent filled with a check once it is. */
@Composable
fun SelectMark(selected: Boolean, modifier: Modifier = Modifier) {
    val label = if (selected) tr("Selected") else tr("Not selected")
    Box(
        modifier.size(Se.l).semantics { contentDescription = label }
            .background(if (selected) Se.Accent else Se.Base.copy(alpha = Se.Tint.Scrim), Se.Soft)
            .border(Se.Size.Hairline, if (selected) Se.Accent else Se.Strong, Se.Soft),
        contentAlignment = Alignment.Center,
    ) { if (selected) Icon(Ph.CHECK, Se.Base, Se.Size.IconS) }
}

/** The wash behind a picked row. */
@Composable
fun Modifier.pickedWash(picked: Boolean, shape: androidx.compose.ui.graphics.Shape = androidx.compose.ui.graphics.RectangleShape): Modifier = if (picked) background(Se.Accent.copy(alpha = Se.Tint.Current), shape) else this

@Composable
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
fun ItemSheet(item: ItemRef, controller: MediaController?, open: (Page) -> Unit, scope: CoroutineScope, close: () -> Unit) {
    @Composable
    fun Item(glyph: Char, words: String, on: Boolean = false, onClick: () -> Unit) = MenuRow(glyph, words, on) { close(); onClick() }
    @Composable
    fun Divider() = Spacer(Modifier.fillMaxWidth().height(Se.Size.Hairline).background(Se.Line))

    val following = DjLock.on()
    val allowed = selectionActions(listOf(item), following)
    val things = listOf(item)
    androidx.compose.material3.ModalBottomSheet(onDismissRequest = close, containerColor = Se.Overlay, shape = sheetShape(), dragHandle = null) {
        SheetBars()
        Column(Modifier.fillMaxWidth().background(Se.Overlay).edge(Se.Strong, top = true).verticalScroll(rememberScrollState()).padding(vertical = Se.xs)) {
            Row(Modifier.padding(horizontal = Se.m, vertical = Se.xs), verticalAlignment = Alignment.CenterVertically) {
                if (item.kind == ItemKind.Artist) ArtistCover(item.id, Se.Size.RowArt) else Cover(item.cover?.let { CoverRef(it, COVER_PX) }, Se.Size.RowArt, if (item.kind == ItemKind.Playlist) Ph.PLAYLIST else Ph.MUSIC_NOTES)
                Column(Modifier.weight(1f).padding(start = Se.s)) {
                    Text(item.title, style = Se.Body.copy(fontWeight = FontWeight.Bold), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    if (item.line.isNotEmpty()) Text(item.line, style = Se.Caption, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            Divider()
            Item(Ph.CHECK_SQUARE, tr("Select")) { Selection.begin(item) }
            Divider()
            if (allowed.play && controller != null) {
                Item(Ph.PLAY, tr("Play")) { scope.launch { ItemActions.play(controller, things) } }
                Item(Ph.SHUFFLE, tr("Shuffle")) { scope.launch { ItemActions.play(controller, things, shuffle = true) } }
                Item(Ph.ARROW_ELBOW_DOWN_RIGHT, tr("Play next")) { scope.launch { ItemActions.playNext(controller, things) } }
                Item(Ph.QUEUE, tr("Add to the queue")) { scope.launch { ItemActions.enqueue(controller, things) } }
            }
            // A radio from an album or an artist (the album's first song opens the queue); a server's things only.
            if (allowed.play && controller != null && !item.local && (item.kind == ItemKind.Album || item.kind == ItemKind.Artist) && Discover.canRadio(item.id) && !ServerKind.jellyfin.value) {
                Item(Ph.RADIO, tr("Start radio")) {
                    scope.launch {
                        val seed = if (item.kind == ItemKind.Album) withContext(Dispatchers.IO) { Library.album(item.id)?.second?.take(1).orEmpty() } else emptyList()
                        Discover.radio(controller, if (item.kind == ItemKind.Album) "album" else "artist", item.id, item.title, seed)
                    }
                }
            }
            if (allowed.playlist) Item(Ph.LIST_PLUS, tr("Add to playlist")) { scope.launch { Selection.adding.value = ItemActions.songsOf(things) to item.title } }
            if (allowed.keep) {
                val kept = keepMeansLetGo(things) { Offline.isKept(it) }
                Item(if (kept) Ph.CLOUD_SLASH else Ph.DOWNLOAD, if (kept) tr("Let go of the offline copy") else tr("Keep offline"), on = kept) { scope.launch { ItemActions.keep(things) } }
            }
            // A share link of an album or a playlist of the server's (not Today's playlist, which renews by itself).
            if (!item.local && !item.mix && !ServerKind.jellyfin.value && (item.kind == ItemKind.Album || item.kind == ItemKind.Playlist)) Item(Ph.SHARE, tr("Share link")) { scope.launch { Discover.share(item.id, item.title) } }
            if (item.kind == ItemKind.Album && item.artistId != null) {
                Divider()
                Item(Ph.MICROPHONE_STAGE, tr("Go to the artist")) { open(Page.ArtistPage(item.artistId)) }
            }
            // What takes something away is last.
            if (allowed.delete) {
                Divider()
                Item(Ph.TRASH, tr("Delete playlist")) { Selection.deleting.value = things }
            }
        }
    }
}

/** Selection mode's top strip (replaces the usual one): cancel, how many are picked, and select all where the list is known. */
@Composable
fun SelectionTopBar() {
    val state = Selection.state.value
    Row(Modifier.fillMaxWidth().background(Se.Raised).edge(Se.Strong, bottom = true).windowInsetsPadding(androidx.compose.foundation.layout.WindowInsets.navigationBars.only(androidx.compose.foundation.layout.WindowInsetsSides.Horizontal)).heightIn(min = Se.Size.HeaderH).padding(start = Se.xs, end = Se.xs), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.xs)) {
        IconButton(Ph.X, tr("Cancel selection"), Se.Primary) { Selection.clear() }
        Text(trf("{0} selected", state.count), style = Se.Subtitle, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        if (state.canSelectAll) IconButton(Ph.SELECTION_ALL, tr("Select all"), if (state.allSelected) Se.Accent else Se.Secondary, on = state.allSelected) { Selection.selectAll() }
    }
}

/** Selection mode's action bar, above the player: icon buttons for what applies to what is picked. Play is the one in the accent. */
@Composable
fun SelectionActionBar(controller: MediaController?, scope: CoroutineScope) {
    val items = Selection.state.value.items
    val allowed = selectionActions(items, DjLock.on())
    Row(Modifier.fillMaxWidth().background(Se.Raised).edge(Se.Strong, top = true).heightIn(min = Se.Size.ActionBar), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceEvenly) {
        if (allowed.play && controller != null) IconButton(Ph.PLAY, tr("Play"), Se.Accent) { scope.launch { ItemActions.play(controller, items); Selection.clear() } }
        if (allowed.queue && controller != null) IconButton(Ph.QUEUE, tr("Add to the queue"), Se.Secondary) { scope.launch { ItemActions.enqueue(controller, items); Selection.clear() } }
        if (allowed.playlist) IconButton(Ph.LIST_PLUS, tr("Add to playlist"), Se.Secondary) { scope.launch { Selection.adding.value = ItemActions.songsOf(items) to trf("{0} selected", items.size) } }
        if (allowed.favourite) {
            val off = items.isNotEmpty() && items.all { Favourites.has(it.id) }
            IconButton(Ph.STAR, if (off) tr("Remove from favourites") else tr("Add to favourites"), if (off) Se.Accent else Se.Secondary, on = off) { scope.launch { ItemActions.favourite(items); Selection.clear() } }
        }
        if (allowed.keep) {
            val kept = keepMeansLetGo(items) { Offline.isKept(it) }
            IconButton(if (kept) Ph.CLOUD_SLASH else Ph.DOWNLOAD, if (kept) tr("Let go of the offline copy") else tr("Keep offline"), if (kept) Se.Accent else Se.Secondary) { scope.launch { ItemActions.keep(items); Selection.clear() } }
        }
        if (allowed.delete) IconButton(Ph.TRASH, tr("Delete playlist"), Se.Secondary) { Selection.deleting.value = items }
    }
}

/** The sheets and questions that the long-press sheet and selection mode open; one call in the page frame. */
@Composable
fun ItemHost(controller: MediaController?, open: (Page) -> Unit, scope: CoroutineScope) {
    Links.asking.value?.let { LinkWarning(it) }
    ItemMenu.open.value?.let { item -> ItemSheet(item, controller, open, scope) { ItemMenu.open.value = null } }
    Selection.adding.value?.let { (songs, name) -> PlaylistSheetFor(songs, name, scope) { Selection.adding.value = null; Selection.clear() } }
    Selection.deleting.value?.let { list ->
        val words = if (list.size == 1) trf("Delete “{0}”? The songs stay in your library; the playlist cannot be brought back.", list[0].title)
        else trf("Delete {0} playlists? The songs stay in your library; the playlists cannot be brought back.", list.size)
        ConfirmDialog(tr(if (list.size == 1) "Delete playlist" else "Delete playlists"), words, "Delete", { Selection.deleting.value = null }) {
            Selection.deleting.value = null
            scope.launch { ItemActions.deletePlaylists(list); Selection.clear() }
        }
    }
}
