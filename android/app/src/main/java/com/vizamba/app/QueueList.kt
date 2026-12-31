package com.vizamba.app

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.zIndex
import androidx.media3.session.MediaController
import kotlin.math.roundToInt
import kotlinx.coroutines.delay

/* The queue, in the full player and in the widget shortcut's popup. */

@Composable
fun QueueList(controller: MediaController?, current: Int, version: Int) {
    // Held readable on the playing card's wash.
    val quiet = onWash(Se.Secondary, 4.5f)
    val lit = onWash(Se.Accent, 4.5f)
    val grip = onWash(Se.Muted, 3f)
    val state = rememberLazyListState()
    val count = controller?.mediaItemCount ?: 0
    val startRow = with(androidx.compose.ui.platform.LocalDensity.current) { (Se.Size.SongCard + Se.xs).toPx() }
    // Rows are a least height, so large text grows them: a drag counts in the height they really have.
    var rowPx by remember { mutableFloatStateOf(startRow) }
    // The row being dragged by its handle, and how far it has moved.
    var dragging by remember { mutableIntStateOf(-1) }
    var dragged by remember { mutableFloatStateOf(0f) }
    var labelPx by remember { mutableFloatStateOf(0f) }
    val playing by rememberUpdatedState(current)
    // The row a drag of `moved` pixels from `from` lands on: the "Up next" label under the playing row is not a row.
    fun aim(from: Int, moved: Float): Int {
        val label = if (playing < count - 1) labelPx else 0f
        val travel = when {
            from <= playing && moved > (playing - from) * rowPx + label / 2 -> moved - label
            from > playing && -moved > (from - playing - 1) * rowPx + label / 2 -> moved + label
            else -> moved
        }
        return (from + (travel / rowPx).roundToInt()).coerceIn(0, (count - 1).coerceAtLeast(0))
    }
    val target = if (dragging >= 0) aim(dragging, dragged) else -1
    LaunchedEffect(current, count) { if (count > 0 && dragging < 0) state.scrollToItem((current - 1).coerceAtLeast(0)) }
    // A queue that changes under a drag rebuilds its rows, and the gesture never reports its end: it is let go of.
    LaunchedEffect(version) { dragging = -1; dragged = 0f }
    var clearAsk by remember { mutableStateOf(false) }
    val hold = holdHaptic()
    // Each row's key stays with its song, so that the rows below a removed one slide up. A row that was dragged is already
    // where it was let go: it does not slide there from where it started.
    val keys = remember(version, count) { occurrenceKeys(List(count) { controller?.getMediaItemAt(it)?.mediaId.orEmpty() }) }
    var dropped by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(dropped) { if (dropped != null) { kotlinx.coroutines.delay(Se.Motion.Page.toLong()); dropped = null } }
    Column(Modifier.fillMaxSize()) {
    // In a party: the DJ's search and the suggestions, or a listener's own; a listener's queue is the DJ's.
    PartyQueueBlock(controller)
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        val dj = Activity.party.value?.leader?.takeIf { PartyFollow.level() != null }
        Column(Modifier.weight(1f)) {
            if (dj != null) Text(trf("{0}'s queue", dj).upper(), style = Se.Label.copy(color = quiet), maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(count(count, "song"), style = Se.Caption.copy(color = quiet), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (count > 0) IconButton(Ph.TRASH, tr("Clear the queue"), enabled = !DjLock.on(), why = DjLock.why()) { if (!DjLock.refuse()) clearAsk = true }
    }
    if (clearAsk) ConfirmDialog(tr("Clear the queue?"), "Playback stops and every song leaves the queue.", "Clear", { clearAsk = false }) { clearAsk = false; controller?.let { it.stop(); it.clearMediaItems() } }
    Box(Modifier.weight(1f).fillMaxWidth()) {
        LazyColumn(Modifier.fillMaxSize().scrollbar(state), state = state, contentPadding = androidx.compose.foundation.layout.PaddingValues(bottom = Se.Size.Bar)) {
            itemsIndexed(List(count) { it }, key = { _, i -> keys[i] }) { _, i ->
                // A row can be drawn once more after the queue has become shorter.
                val queued = controller?.takeIf { i < it.mediaItemCount }?.getMediaItemAt(i)
                val playingNow = i == current
                val lifted = i == dragging
                val drop = {
                    if (!DjLock.refuse()) {
                        controller?.removeMediaItem(i)
                        // The one notice, with its Undo, also over the full player.
                        queued?.let { item ->
                            Say.it(
                                trf("Removed “{0}”", item.mediaMetadata.title ?: ""), NoticeKind.Done,
                                tr("Undo") to { controller?.let { c -> c.addMediaItem(i.coerceAtMost(c.mediaItemCount), item) } },
                                lasts = Se.Motion.Undo.toInt(),
                            )
                        }
                    }
                }
                val swipe = if (DjLock.on() || dragging >= 0) null else SwipeAction(Ph.X, tr("Remove from the queue"), drop)
                Column(rowMotion(slide = keys[i].substringBeforeLast('#') != dropped).zIndex(if (lifted) 1f else 0f)) {
                // The gap to the next card is part of the row, so that a drag counts whole rows.
                Box(Modifier.onSizeChanged { rowPx = it.height.toFloat() }.padding(bottom = Se.xs)) {
                SwipeRow(right = swipe, left = swipe, shape = coverShape(Se.Size.CoverLarge)) {
                Row(
                    Modifier.fillMaxWidth()
                        .graphicsLayer { translationY = if (lifted) dragged else 0f; alpha = if (i < current && !lifted) Se.Tint.Played else 1f }
                        .queueRowActions(i, count, DjLock.on()) { from, to -> if (!DjLock.refuse()) controller?.moveMediaItem(from, to) }
                        .then(if (lifted) Modifier.background(Se.Lifted, coverShape(Se.Size.CoverLarge)) else Modifier)
                        .songCard(playingNow)
                        .then(if (dragging >= 0 && i == target && !lifted) Modifier.background(Se.Accent.copy(alpha = Se.Tint.Drop)) else Modifier)
                        .then(if (lifted) Modifier.border(Se.Size.Rail, Se.Accent.copy(alpha = Se.Tint.Outline), coverShape(Se.Size.CoverLarge)) else Modifier)
                        .clickable { if (!DjLock.refuse()) controller?.seekTo(i, 0) }
                        .heightIn(min = Se.Size.SongCard).padding(start = Se.s - Se.Size.Rail),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box {
                        Cover(coverOfItem(queued, COVER_PX), Se.Size.RowArt, tileOf(queued))
                        if (playingNow) Box(Modifier.matchParentSize().clip(coverShape(Se.Size.RowArt)).background(Se.Base.copy(alpha = Se.Tint.Scrim)), contentAlignment = Alignment.Center) { PlayingBars(CurrentSong.playing.value) }
                    }
                    Column(Modifier.weight(1f).padding(start = Se.s)) {
                        val open = LocalOpen.current
                        val artist = queued?.mediaMetadata?.artist?.toString() ?: ""
                        val marked = labelled(queued?.mediaId)
                        val tap = { if (!DjLock.refuse()) controller?.seekTo(i, 0); Unit }
                        NameLine(queued?.mediaMetadata?.title?.toString() ?: "", Se.Body.copy(color = if (playingNow) lit else Se.Primary, fontWeight = FontWeight.Bold), if (marked && artist.isEmpty()) { -> LocalMark(tap) } else null)
                        if (artist.isNotEmpty()) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.xs)) {
                            Link(artist, Se.Caption.copy(color = quiet), queued?.mediaMetadata?.extras?.getString("artistId")?.let { id -> { open(Page.ArtistPage(id)) } }, Modifier.weight(1f, fill = false))
                            if (marked) LocalMark(tap)
                        }
                    }
                    // A favourite says so, as on song rows.
                    if (libraryId(queued?.mediaId)?.let(Favourites::has) == true) Icon(Ph.STAR, lit, Se.Size.IconS, Modifier.padding(end = Se.xs))
                    IconButton(Ph.X, tr("Remove from the queue"), quiet, onClick = drop)
                    Spacer(Modifier.width(Se.xs))
                    Box(
                        Modifier.size(Se.Target).pointerInput(count, version) {
                            detectDragGestures(
                                onDragStart = { hold(); dragging = i; dragged = 0f },
                                onDragEnd = {
                                    // Worked out now from the live state (a value captured when the gesture began would be stale).
                                    val from = dragging
                                    val to = aim(from, dragged)
                                    if (from >= 0 && to != from && !DjLock.refuse()) {
                                        dropped = keys.getOrNull(from)?.substringBeforeLast('#')
                                        // The list stays where it is instead of following the first row if that is the one that moves.
                                        state.requestScrollToItem(state.firstVisibleItemIndex, state.firstVisibleItemScrollOffset)
                                        controller?.moveMediaItem(from, to)
                                    }
                                    dragging = -1
                                    dragged = 0f
                                },
                                onDragCancel = { dragging = -1; dragged = 0f },
                            ) { change, drag ->
                                change.consume()
                                dragged += drag.y
                            }
                        },
                        contentAlignment = Alignment.Center,
                    ) { GripHandle(grip) }
                }
                }
                }
                // What has played is above, what plays is marked, and what comes is named here.
                if (playingNow && i < count - 1) Column(Modifier.onSizeChanged { labelPx = it.height.toFloat() }.padding(top = Se.m, bottom = Se.xs)) {
                    Text("${tr("Up next")} · ${count(count - i - 1, "song")}".upper(), style = Se.Label.copy(color = quiet), maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                }
            }
        }
    }
    }
}

/** Two columns of three dots: what you grab to move a row. */
@Composable
fun GripHandle(color: Color = Se.Muted) {
    androidx.compose.foundation.Canvas(Modifier.size(width = Se.Size.Grip, height = Se.Size.Grip)) {
        val r = Se.Size.GripDot.toPx()
        for (c in 0..1) for (row in 0..2) drawCircle(color, r, androidx.compose.ui.geometry.Offset(size.width * (0.25f + 0.5f * c), size.height * (0.15f + 0.35f * row)))
    }
}
