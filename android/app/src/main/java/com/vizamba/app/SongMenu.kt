package com.vizamba.app

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.foundation.layout.heightIn
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.media3.session.MediaController
import kotlinx.coroutines.launch

/** Opens the menu of a song (a long press on its row, or its dots button). */
val LocalSongMenu = compositionLocalOf<(Song) -> Unit> { {} }

/** Opens the same menu for a song on a playlist of this phone: it can then be taken off that playlist. */
val LocalListMenu = compositionLocalOf<(Song, String) -> Unit> { { _, _ -> } }

/** One row of a menu or a sheet: its icon on the content's left edge, its words in one column. */
@Composable
fun MenuRow(glyph: Char, words: String, on: Boolean = false, enabled: Boolean = true, onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = Se.Target).clickable(enabled = enabled, onClick = onClick).padding(horizontal = Se.m), verticalAlignment = Alignment.CenterVertically) {
        Icon(glyph, if (!enabled) Se.Disabled else if (on) Se.Accent else Se.Secondary, Se.Size.MenuIcon)
        Spacer(Modifier.width(Se.s))
        Text(words, style = if (enabled) Se.Body else Se.Body.copy(color = Se.Disabled), maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
    }
}

@Composable
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
fun SongMenu(song: Song, controller: MediaController?, open: (Page) -> Unit, say: (String) -> Unit, scope: kotlinx.coroutines.CoroutineScope, inList: String?, addToPlaylist: () -> Unit, close: () -> Unit) {
    @Composable
    fun Item(glyph: Char, words: String, on: Boolean = false, onClick: () -> Unit) = MenuRow(glyph, words, on) { close(); onClick() }
    @Composable
    fun Divider() = Spacer(Modifier.fillMaxWidth().height(Se.Size.Hairline).background(Se.Line))

    val lyrics by androidx.compose.runtime.produceState(LyricsState(), song.id) { value = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { lyricsState(song.id) } }
    fun lyricsChange(bringBack: Boolean) = scope.launch {
        val done = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { changeLyrics(song.id, bringBack) }
        if (!done) say(tr("Could not change the lyrics of this song."))
        else {
            LyricsChanged.intValue++
            say(if (bringBack) tr("Lyrics are allowed on this song again.") else tr("Removed those lyrics from this song. Its menu brings them back."))
        }
    }

    androidx.compose.material3.ModalBottomSheet(onDismissRequest = close, containerColor = Se.Overlay, shape = sheetShape(), dragHandle = null) {
        SheetBars()
        Column(Modifier.fillMaxWidth().background(Se.Overlay).edge(Se.Strong, top = true).verticalScroll(androidx.compose.foundation.rememberScrollState()).padding(vertical = Se.xs)) {
            Row(Modifier.padding(horizontal = Se.m, vertical = Se.xs), verticalAlignment = Alignment.CenterVertically) {
            Cover(song.coverArt?.let { CoverRef(it, COVER_PX) }, Se.Size.RowArt)
            Column(Modifier.weight(1f).padding(start = Se.s)) {
                Text(song.title, style = Se.Body.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.Bold), maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
                Text(listOf(song.artist, song.album).filter { it.isNotEmpty() }.joinToString(" · "), style = Se.Caption, maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
            }
            }
            Divider()
            Item(Ph.CHECK_SQUARE, tr("Select")) { Selection.begin(song.ref()) }
            Divider()
            // A party's listener: only what the DJ allows (the song goes to the DJ's queue, or is suggested to the DJ).
            // Only a server can pass a song on: a file of this phone is offered to nobody and kept nowhere else.
            val mine = isLocal(song.id)
            when (if (mine) null else PartyFollow.level()) {
                "add" -> Item(Ph.QUEUE, tr("Add to the DJ's queue")) { PartyFollow.forDj(song) }
                "suggest" -> Item(Ph.SHARE_NETWORK, tr("Suggest to the DJ")) { PartyFollow.forDj(song) }
                else -> {}
            }
            val queueing = controller != null && PartyFollow.level() == null
            if (controller != null && queueing) {
                Item(Ph.PLAY, tr("Play")) { playQueue(controller, listOf(song), 0) }
                Item(Ph.ARROW_ELBOW_DOWN_RIGHT, tr("Play next")) {
                    if (DjLock.refuse()) return@Item
                    controller.addMediaItem(if (controller.mediaItemCount == 0) 0 else controller.currentMediaItemIndex + 1, mediaItemOf(song))
                    if (controller.mediaItemCount == 1) { controller.prepare(); controller.play() }
                    say(tr("Playing next"))
                }
                Item(Ph.QUEUE, tr("Add to the queue")) { addToQueue(controller, song) }
                if (Devices.ready() && !mine) Item(Ph.DEVICES, tr("Play on…")) { Devices.sheet.value = DeviceSheet(song) }
                if (Discover.canRadio(song.id)) Item(Ph.RADIO, tr("Start radio")) { scope.launch { Discover.radio(controller, "song", song.id, song.title, listOf(song)) } }
            }
            // Where this phone's sound goes: in the menu of the song that plays, in a party too.
            val playing = libraryId(controller?.currentMediaItem?.mediaId) == song.id
            if (playing) Item(outputGlyph(Outputs.all.value[Outputs.current.value]?.kind ?: OutputKind.Speaker), tr("Sound output")) { Outputs.sheet.value = true }
            if (queueing || playing) Divider()
            // Playlists are changed on the phone only for its own music.
            if (mine) Item(Ph.LIST_PLUS, tr("Add to playlist")) { addToPlaylist() }
            // Passing it on to people with Vizamba (a server's song, with the Activity service).
            if (canPassOn(song.id)) {
                Item(Ph.SHARE_NETWORK, tr("Suggest to someone")) { suggestingSong.value = song }
            }
            // A link for someone without Vizamba, made by the server (only a server's song has one).
            if (!mine) Item(Ph.SHARE, tr("Share link")) { scope.launch { Discover.share(song.id, song.title) } }
            val fav = Favourites.has(song.id)
            Item(Ph.STAR, if (fav) tr("Remove from favourites") else tr("Favourite"), on = fav) { scope.launch { Favourites.toggle(song.id).takeIf { it.isNotEmpty() }?.let(say) } }
            if (!mine) {
                val kept = Offline.isKept("song:${song.id}")
                Item(if (kept) Ph.CLOUD_SLASH else Ph.DOWNLOAD, if (kept) tr("Let go of the offline copy") else tr("Keep offline"), on = kept) {
                    scope.launch {
                        val problem = Offline.toggle("song", song.id)
                        if (problem.isNotEmpty()) say(problem)
                        else if (kept) Say.it(tr("The offline copy was removed."), NoticeKind.Done, tr("Undo") to { Offline.keepAgain("song", song.id) })
                    }
                }
            }
            // A wrong match can be taken off the song, and brought back.
            if (lyrics.has) Item(Ph.X, tr("Remove its lyrics")) { lyricsChange(false) }
            if (lyrics.removed) Item(Ph.ARROW_COUNTER_CLOCKWISE, tr("Bring its lyrics back")) { lyricsChange(true) }
            if (song.albumId != null || song.artistId != null) Divider()
            song.albumId?.let { id -> Item(Ph.VINYL_RECORD, tr("Go to the album")) { open(Page.AlbumPage(id)) } }
            song.artistId?.let { id -> Item(Ph.MICROPHONE_STAGE, tr("Go to the artist")) { open(Page.ArtistPage(id)) } }
            // What takes something away is last.
            if (inList != null) {
                Divider()
                Item(Ph.X, tr("Remove from the playlist")) {
                    scope.launch {
                        val problem = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { Library.removeFromPlaylist(inList, song.id) }.problem
                        if (problem == null) {
                            LocalMusic.version.intValue++
                            Say.it(tr("Removed from the playlist."), NoticeKind.Done, tr("Undo") to {
                                Offline.undoScope.launch {
                                    kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { Library.addToPlaylist(inList, song.id) }
                                    LocalMusic.version.intValue++
                                }
                            })
                        } else say(tr(problem))
                    }
                }
            }
        }
    }
}
