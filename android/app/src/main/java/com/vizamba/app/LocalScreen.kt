package com.vizamba.app

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.media3.session.MediaController
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The player, for screens deep in the tree. */
val LocalPlayerController = compositionLocalOf<MediaController?> { null }

@Composable
fun LocalScreen() {
    val context = LocalContext.current
    val controller = LocalPlayerController.current
    val scope = rememberCoroutineScope()
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        if (uri != null) {
            val first = LocalMusic.folder.value == null
            LocalMusic.choose(context, uri)
            scope.launch {
                LocalMusic.scan(context)
                // Without a server the first folder makes a library: Home shows it.
                if (first && !LocalMusic.unreadable.value && withContext(Dispatchers.IO) { Library.counts()?.hasServer } == false) Launch.page.value = "home"
            }
        }
    }
    if (LocalMusic.folder.value == null) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            EmptyState(Ph.MUSIC_NOTES, tr("Music on this phone"), tr("Pick the folder your music files are in. Vizamba reads them where they are and plays them without a server."), tr("Choose folder") to { picker.launch(null) })
        }
        return
    }
    val songs by produceState(emptyList<Song>(), LocalMusic.version.intValue) { value = withContext(Dispatchers.IO) { Library.localSongs() } }
    Column(Modifier.fillMaxSize()) {
        // The music is the page: the folder's two actions are icons beside the count, not framed words above it.
        SectionHeader(if (LocalMusic.scanning.value) tr("Reading the folder…") else count(songs.size, "song")) {
            IconButton(Ph.FOLDER_OPEN, tr("Change folder"), Se.Secondary) { picker.launch(null) }
            IconButton(Ph.ARROWS_CLOCKWISE, tr("Scan again"), enabled = !LocalMusic.scanning.value) { scope.launch { LocalMusic.scan(context) } }
        }
        if (LocalMusic.unreadable.value) Text(tr("This folder cannot be read."), style = Se.Caption, modifier = Modifier.padding(start = Se.m, end = Se.m, bottom = Se.xs))
        SeLazyColumn(Modifier.fillMaxSize(), contentPadding = androidx.compose.foundation.layout.PaddingValues(bottom = Se.Size.ListEnd)) {
            itemsIndexed(songs, key = { _, s -> s.id }) { i, s -> androidx.compose.foundation.layout.Box(rowMotion()) { SongCard(s) { controller?.let { playQueue(it, songs, i) } } } }
        }
    }
}
