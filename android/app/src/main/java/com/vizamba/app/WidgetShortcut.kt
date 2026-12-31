package com.vizamba.app

import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.VectorConverter
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlin.math.roundToInt

private val widgets = listOf("Queue" to Ph.QUEUE, "Lyrics" to Ph.QUOTES, "Visualizer" to Ph.CHART_BAR, "Equalizer" to Ph.SLIDERS, "Party" to Ph.USERS_THREE)
private val sizes = listOf("Small" to (Se.Size.PopupS to 0.45f), "Medium" to (Se.Size.PopupM to 0.6f), "Large" to (Se.Size.PopupL to 0.78f))
// (The stored choice: 2 is the accent, anything else the default; 1 was Black, gone 2026-12-25.)
private fun fillOf(bg: Int): Color = if (bg == 2) Se.Accent.copy(alpha = Se.Tint.On).compositeOver(Se.Base) else Se.Overlay


@Composable
fun WidgetShortcut(controller: MediaController?, openProfile: (String) -> Unit, openPage: (Page) -> Unit, playSong: (String) -> Unit) {
    if (!Settings.dockVisible.value) return
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    var open by remember { mutableStateOf(false) }
    var options by remember { mutableStateOf(false) }
    androidx.activity.compose.BackHandler(enabled = open) { open = false }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val w = with(density) { maxWidth.toPx() }
        val h = with(density) { maxHeight.toPx() }
        val button = with(density) { Se.Target.toPx() }
        val margin = with(density) { Se.m.toPx() }
        // The four resting places: 0 top left, 1 top right, 2 bottom left, 3 bottom right.
        // At the top it sits in the page header's row, centred on its title (headers keep that corner free).
        val headerTop = with(density) { Se.xs.toPx() }
        fun place(corner: Int) = Offset(if (corner % 2 == 0) margin else w - margin - button, if (corner < 2) headerTop else h - margin - button)
        val position = remember { Animatable(Offset.Zero, Offset.VectorConverter) }
        var dragging by remember { mutableStateOf(false) }
        var guide by remember { mutableIntStateOf(Settings.dockCorner.value) }
        LaunchedEffect(w, h) { if (w > 0) position.snapTo(place(Settings.dockCorner.value)) }
        fun nearest(p: Offset): Int = (if (p.y + button / 2 < h / 2) 0 else 2) + (if (p.x + button / 2 < w / 2) 0 else 1)
        val corner = Settings.dockCorner.value
        val onBottom = corner >= 2
        val onRight = corner % 2 == 1
        val fill = fillOf(Settings.dockBg.value)

        // The drop box: where it will rest if let go now.
        if (dragging) {
            val at = place(guide)
            Box(Modifier.offset { IntOffset(at.x.roundToInt(), at.y.roundToInt()) }.size(Se.Target).background(Se.Accent.copy(alpha = Se.Tint.Drop), Se.Soft).border(Se.Size.Hairline, Se.Accent.copy(alpha = Se.Tint.Outline), Se.Soft))
        }
        if (open && !dragging) {
            val (sizeW, sizeShare) = sizes[Settings.dockSize.value.coerceIn(0, 2)].second
            val popupW = minOf(maxWidth - Se.m * 2, sizeW)
            val popupH = (maxHeight - Se.Target - Se.m * 2 - Se.xs) * sizeShare
            val btn = position.value
            val x = with(density) { if (onRight) (btn.x + button).toDp() - popupW else btn.x.toDp() }.coerceIn(Se.m, (maxWidth - popupW - Se.m).coerceAtLeast(Se.m))
            val y = if (onBottom) with(density) { btn.y.toDp() } - Se.xs - popupH else with(density) { (btn.y + button).toDp() } + Se.xs
            Column(Modifier.offset(x, y.coerceAtLeast(Se.m)).arriving(Unit, Se.Motion.Enter, first = true).width(popupW).height(popupH).background(fill, Se.Soft).border(Se.Size.Hairline, Se.Strong, Se.Soft).clipToBounds().pointerInput(Unit) { detectTapGestures { } }) {
                Row(Modifier.fillMaxWidth().height(Se.Target).padding(start = Se.m, end = Se.xs), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.xs)) {
                    val picks = Settings.dockItem.value == 2
                    val room = headRoom(popupW.value, icons = 2, closes = false, party = false, picks = picks)
                    // With no room for both, the drop-down stands where the title does.
                    if (room.words) Text(tr(widgets[Settings.dockItem.value].first).upper(), style = Se.Label, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                    if (picks) VisualizerPick(room.pick.dp)
                    if (!room.words) Spacer(Modifier.weight(1f))
                    Box {
                        IconButton(Ph.DOTS_THREE, tr("Shortcut options"), Se.Secondary) { options = true }
                        SeMenu(expanded = options, onDismiss = { options = false }) {
                            widgets.forEachIndexed { i, (name, glyph) ->
                                DropdownMenuItem(
                                    leadingIcon = { Icon(glyph, if (i == Settings.dockItem.value) Se.Accent else Se.Secondary, Se.Size.IconM) },
                                    text = { Text(tr(name), style = Se.Body.copy(color = if (i == Settings.dockItem.value) Se.Accent else Se.Primary)) },
                                    onClick = { Settings.dockItem.value = i; Settings.saveDock(context); options = false },
                                )
                            }
                            DropdownMenuItem(text = { Text(trf("Popup size: {0}", tr(sizes[Settings.dockSize.value].first)), style = Se.Body) }, onClick = { Settings.dockSize.value = (Settings.dockSize.value + 1) % 3; Settings.saveDock(context) })
                            DropdownMenuItem(text = { Text(trf("Background: {0}", tr(if (Settings.dockBg.value == 2) "Accent" else "Default")), style = Se.Body) }, onClick = { Settings.dockBg.value = if (Settings.dockBg.value == 2) 0 else 2; Settings.saveDock(context) })
                            DropdownMenuItem(text = { Text(tr("Hide the shortcut"), style = Se.Body) }, onClick = { options = false; open = false; Settings.dockVisible.value = false; Settings.saveDock(context); Say.it(tr("The shortcut is hidden. Switch it on in Settings.")) })
                        }
                    }
                    IconButton(Ph.MINUS, tr("Shrink to the shortcut"), Se.Secondary) { open = false }
                }
                Box(Modifier.weight(1f).fillMaxWidth()) {
                    when (Settings.dockItem.value) {
                        0 -> QueuePanel(controller)
                        1 -> LyricsPanel(controller)
                        2 -> VisualizerView()
                        3 -> Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) { EqualizerBody() }
                        else -> PartyScreen(openProfile, playSong, headless = true, open = openPage)
                    }
                }
            }
        }
        // The button: it follows the finger while dragged and glides to the corner it will rest in.
        val btn = position.value
        Box(
            Modifier.offset { IntOffset(btn.x.roundToInt(), btn.y.roundToInt()) }.graphicsLayer { alpha = if (ListMotion.moving.value && !open && !dragging) 0.35f else 1f }.size(Se.Target).background(fill, Se.Soft).border(Se.Size.Hairline, if (open) Se.Accent else Se.Strong, Se.Soft)
                .pointerInput(w, h) {
                    detectDragGestures(
                        onDragStart = { dragging = true; guide = nearest(position.value) },
                        onDragEnd = {
                            dragging = false
                            Settings.dockCorner.value = guide
                            Settings.saveDock(context)
                            scope.launch { position.animateTo(place(guide), tweenFor(Se.Motion.State, moves(), androidx.compose.animation.core.FastOutSlowInEasing)) }
                        },
                        onDragCancel = { dragging = false; scope.launch { position.animateTo(place(Settings.dockCorner.value), tweenFor(Se.Motion.State, moves(), androidx.compose.animation.core.FastOutSlowInEasing)) } },
                    ) { change, drag ->
                        change.consume()
                        scope.launch { position.snapTo(Offset((position.value.x + drag.x).coerceIn(0f, w - button), (position.value.y + drag.y).coerceIn(0f, h - button))) }
                        guide = nearest(Offset(position.value.x + drag.x, position.value.y + drag.y))
                    }
                }
                .semantics { contentDescription = if (open) tr("Shrink to the shortcut") else trf("Open {0}", tr(widgets[Settings.dockItem.value].first)) }
                .clickable(onClickLabel = if (open) tr("Shrink to the shortcut") else trf("Open {0}", tr(widgets[Settings.dockItem.value].first))) { open = !open },
            contentAlignment = Alignment.Center,
        ) { Icon(widgets[Settings.dockItem.value].second, if (open) Se.Accent else Se.Secondary, Se.Size.IconL) }
    }
}

/** The queue as a panel (it follows the player by itself). */
@Composable
fun QueuePanel(controller: MediaController?) {
    var current by remember { mutableIntStateOf(controller?.currentMediaItemIndex ?: 0) }
    var version by remember { mutableIntStateOf(0) }
    DisposableEffect(controller) {
        val listener = object : Player.Listener {
            override fun onEvents(player: Player, events: Player.Events) {
                current = player.currentMediaItemIndex
                version++
            }
        }
        controller?.addListener(listener)
        onDispose { controller?.removeListener(listener) }
    }
    // Its rows and count start on the strip's title.
    Box(Modifier.fillMaxSize().padding(horizontal = Se.m)) { QueueList(controller, current, version) }
}

/** The lyrics of the playing song as a panel. */
@Composable
fun LyricsPanel(controller: MediaController?) {
    var item by remember { mutableStateOf<MediaItem?>(controller?.currentMediaItem) }
    DisposableEffect(controller) {
        val listener = object : Player.Listener {
            override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) { item = mediaItem }
        }
        controller?.addListener(listener)
        onDispose { controller?.removeListener(listener) }
    }
    val songId = libraryId(item?.mediaId) ?: ""
    val lrclib = Settings.lrclib.value
    var loaded by remember(songId, lrclib) { mutableStateOf(false) }
    val lyrics by androidx.compose.runtime.produceState<Lyrics?>(null, songId, lrclib, LyricsChanged.intValue) {
        value = null
        loaded = false
        if (songId.isNotEmpty()) value = withContext(Dispatchers.IO) { fetchLyrics(songId, lrclib) }
        loaded = true
    }
    Box(Modifier.fillMaxSize().padding(horizontal = Se.m)) { LyricsView(lyrics, loaded, controller, songId) }
}
