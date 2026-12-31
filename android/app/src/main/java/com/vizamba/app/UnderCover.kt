package com.vizamba.app

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.media3.common.MediaItem
import androidx.media3.session.MediaController
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** The lyrics of a song and whether they have been looked for yet; they are asked for only while something shows them (`wanted`). */
class SongLyrics(val lyrics: Lyrics?, val loaded: Boolean)

@Composable
fun songLyrics(songId: String, wanted: Boolean): SongLyrics {
    val lrclib = Settings.lrclib.value
    // Kept with its song: between two songs the words of the one before are never shown, not for a frame.
    val found by produceState<Pair<String, Lyrics?>?>(null, songId, lrclib, LyricsChanged.intValue, wanted) {
        if (!wanted) return@produceState
        if (value?.first != songId) value = null
        value = songId to if (songId.isEmpty()) null else withContext(Dispatchers.IO) { fetchLyrics(songId, lrclib) }
    }
    val own = found?.takeIf { it.first == songId }
    return SongLyrics(own?.second, own != null)
}

/** The line being sung, or the song that follows, in a place `room` high. Nothing where there is neither, and nothing moves for it. */
@Composable
fun UnderCoverPlace(what: UnderCover, room: Dp, lyrics: Lyrics?, next: MediaItem?, controller: MediaController?, openLyrics: () -> Unit, openQueue: () -> Unit) {
    val line = with(LocalDensity.current) { Se.LyricsLineUnder.toDp() }
    val lines = underLines(room.value, Se.Size.UnderCover.value, line.value, Se.m.value)
    Box(Modifier.fillMaxSize().padding(horizontal = Se.m), contentAlignment = Alignment.CenterStart) {
        when (what) {
            UnderCover.Lyrics -> if (lyrics?.synced == true) SungLine(lyrics, controller, lines, openLyrics)
            UnderCover.Next -> if (next != null) NextSong(next, room, openQueue)
        }
    }
}

/** The line being sung, filling with the accent as it is sung; before the first one there is none. */
@Composable
private fun SungLine(lyrics: Lyrics, controller: MediaController?, lines: Int, open: () -> Unit) {
    var now by remember(lyrics) { mutableLongStateOf(controller?.currentPosition ?: 0L) }
    LaunchedEffect(lyrics, controller) {
        while (true) {
            // Paused, the place is only looked at now and then (a seek moves it).
            if (controller?.isPlaying == true) { kotlinx.coroutines.delay(untilBeat(android.os.SystemClock.uptimeMillis(), Se.Motion.QuickBeat)); withFrameNanos { } } else kotlinx.coroutines.delay(Se.Motion.State.toLong())
            now = controller?.currentPosition ?: 0L
        }
    }
    val at = currentLine(lyrics.lines, now) ?: return
    val line = lyrics.lines[at]
    Text(
        sungText(line, nextStart(lyrics.lines, at), now, Se.Accent, Se.Primary),
        style = Se.Title.copy(color = Se.Accent, fontWeight = FontWeight.Bold, lineHeight = Se.LyricsLineUnder), maxLines = lines, overflow = TextOverflow.Ellipsis,
        modifier = Modifier.fillMaxWidth().arriving(at).clickable(onClickLabel = tr("Show the lyrics"), onClick = open).padding(vertical = Se.xs),
    )
}

/** The song that follows, as a song card with NEXT over its name; a slimmer one in a low place. */
@Composable
private fun NextSong(item: MediaItem, room: Dp, open: () -> Unit) {
    val slim = room < Se.Size.SongCard + Se.xs
    Row(
        Modifier.fillMaxWidth().arriving(item.mediaId).songCard().clickable(onClickLabel = tr("Show the queue"), onClick = open)
            .heightIn(min = if (slim) Se.Size.SongCardSlim else Se.Size.SongCard).padding(start = Se.s - Se.Size.Rail, end = Se.s),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.s),
    ) {
        Cover(coverOfItem(item, COVER_PX), if (slim) Se.Size.AvatarM else Se.Size.RowArt)
        Column(Modifier.weight(1f)) {
            Text(tr("Next").upper(), style = Se.Label, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(item.mediaMetadata.title?.toString() ?: "", style = Se.Body.copy(fontWeight = FontWeight.Bold), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        item.mediaMetadata.artist?.toString()?.takeIf { it.isNotEmpty() }?.let { Text(it, style = Se.Caption, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.widthIn(max = Se.Size.TileMin)) }
    }
}
