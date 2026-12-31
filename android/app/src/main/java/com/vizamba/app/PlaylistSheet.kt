package com.vizamba.app

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * The places a song of this phone can go, as a sheet with the song menu's rows: a new playlist, the playlists of the phone,
 * then the server's, faded, with the reason. `scope` outlives the sheet.
 */
@Composable
fun PlaylistSheet(song: Song, scope: CoroutineScope, close: () -> Unit) = PlaylistSheetFor(listOf(song), song.title, scope, close)

/** The same for several songs at once (an album, a selection): `name` says what is being put on a playlist. */
@Composable
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
fun PlaylistSheetFor(songs: List<Song>, name: String, scope: CoroutineScope, close: () -> Unit) {
    var naming by remember { mutableStateOf(false) }
    val lists by produceState(emptyList<Playlist>(), songs.size) { value = withContext(Dispatchers.IO) { Library.playlists().filterNot { isMix(it.comment) } } }
    fun told(change: PlaylistChange, done: String, kind: NoticeKind) {
        if (change.problem != null) Say.it(tr(change.problem), NoticeKind.Problem)
        else {
            LocalMusic.version.intValue++
            Say.it(done, kind)
        }
    }
    if (naming) {
        NameDialog(tr("New playlist"), tr("Create"), close) { typed ->
            close()
            scope.launch { told(withContext(Dispatchers.IO) { Library.newPlaylistWith(songs.map { it.id }, typed) }, trf("Created “{0}”.", typed.trim()), NoticeKind.Done) }
        }
        return
    }
    val (here, there) = lists.partition { isLocal(it.id) }
    androidx.compose.material3.ModalBottomSheet(onDismissRequest = close, containerColor = Se.Overlay, shape = sheetShape(), dragHandle = null) {
        SheetBars()
        Column(Modifier.fillMaxWidth().background(Se.Overlay).edge(Se.Strong, top = true).verticalScroll(rememberScrollState()).padding(vertical = Se.xs)) {
            Column(Modifier.padding(horizontal = Se.m, vertical = Se.xs)) {
                Text(tr("Add to playlist"), style = Se.Body.copy(fontWeight = FontWeight.Bold))
                Text(name, style = Se.Caption, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            Spacer(Modifier.fillMaxWidth().height(Se.Size.Hairline).background(Se.Line))
            MenuRow(Ph.PLUS, tr("New playlist")) { naming = true }
            here.forEach { list ->
                MenuRow(Ph.PLAYLIST, list.name) {
                    close()
                    scope.launch {
                        val (added, problem) = withContext(Dispatchers.IO) { Library.addAllToPlaylist(list.id, songs.map { it.id }) }
                        if (problem == null && added == 0) Say.it(trf("It is already in “{0}”.", list.name))
                        else told(PlaylistChange(added > 0, problem), trf("Added to “{0}”.", list.name), NoticeKind.Done)
                    }
                }
            }
            if (there.isNotEmpty()) {
                Spacer(Modifier.fillMaxWidth().height(Se.Size.Hairline).background(Se.Line))
                // The remark starts in the words' column of the rows it is about.
                Text(tr("The server cannot hold files from this device."), style = Se.Caption.copy(color = Se.Secondary), modifier = Modifier.padding(start = Se.m + Se.Size.MenuIcon + Se.s, end = Se.m, top = Se.s, bottom = Se.xxs))
                there.forEach { MenuRow(Ph.PLAYLIST, it.name, enabled = false) {} }
            }
        }
    }
}

/** A box asking for a name, in the confirmation's shape. */
@Composable
private fun NameDialog(title: String, yes: String, no: () -> Unit, confirm: (String) -> Unit) {
    var name by remember { mutableStateOf("") }
    androidx.compose.ui.window.Dialog(onDismissRequest = no) {
        Column(Modifier.fillMaxWidth().background(Se.Overlay, Se.Soft).border(Se.Size.Hairline, Se.Strong, Se.Soft).padding(Se.m)) {
            Text(title, style = Se.Subtitle)
            Spacer(Modifier.height(Se.s))
            Field("", name, KeyboardType.Text, placeholder = tr("Name")) { name = it }
            Spacer(Modifier.height(Se.m))
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(Se.xs, Alignment.End)) {
                QuietButton(tr("Cancel"), onClick = no)
                WordsButton(yes, primary = true, enabled = name.isNotBlank()) { confirm(name) }
            }
        }
    }
}
