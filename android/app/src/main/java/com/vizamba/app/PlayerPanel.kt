package com.vizamba.app

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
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
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.media3.common.Player
import androidx.media3.session.MediaController

internal fun clock(ms: Long): String {
    val s = (ms / 1000).coerceAtLeast(0)
    return "%d:%02d".format(s / 60, s % 60)
}

/** The song's line with its two times; a station has a plain line and LIVE. `bare` leaves the times out, where there is no room. */
@Composable
fun PlayerProgress(at: PlayerNow, controller: MediaController?, low: Boolean, bare: Boolean) {
    Column(Modifier.fillMaxWidth().padding(start = Se.m, end = Se.m, top = if (low) 0.dp else Se.xs, bottom = if (bare) 0.dp else if (low) Se.xs else Se.m)) {
        if (at.live) Box(Modifier.fillMaxWidth().height(Se.xl), contentAlignment = Alignment.Center) { Box(Modifier.fillMaxWidth().height(Se.Size.SeekBar).background(Se.Track)) }
        else SeekBar(if (at.duration > 0) at.position.toFloat() / at.duration else 0f, at.position, at.duration, at.playing) { f -> controller?.seekTo((f * at.duration).toLong()) }
        if (!bare) Row(Modifier.fillMaxWidth()) {
            Text(if (at.live) tr("LIVE") else clock(at.position), style = Se.Clock, modifier = Modifier.weight(1f))
            if (!at.live) Text(clock(at.duration), style = Se.Clock)
        }
    }
}

@Composable
private fun SeekBar(fraction: Float, positionMs: Long, durationMs: Long, playing: Boolean, onSeek: (Float) -> Unit) {
    // A party member watches the line move; only the DJ takes hold of it.
    val locked = DjLock.on()
    var width by remember { mutableIntStateOf(1) }
    var dragging by remember { mutableFloatStateOf(-1f) }
    // The line moves on and the wave rolls while the song plays and Animations are on; only the canvas is drawn again.
    val moving = playing && moves()
    var roll by remember { mutableStateOf(SeekRoll()) }
    // The song's place is read a few times a second; every frame moves the line on from there.
    val read by rememberUpdatedState(fraction)
    val rate by rememberUpdatedState(if (moving && durationMs > 0 && dragging < 0f) 1000f / durationMs else 0f)
    var glided by remember { mutableFloatStateOf(fraction) }
    LaunchedEffect(moving) {
        var last = 0L
        glided = read
        while (moving || roll.life > 0f) {
            withFrameNanos { now ->
                if (last != 0L) {
                    val dt = (now - last) / 1e9f
                    roll = seekWaveStep(roll, moving, dt)
                    glided = seekGlide(glided, read, rate, dt)
                }
                last = now
            }
        }
    }
    Box(
        Modifier.fillMaxWidth().height(Se.xl).onSizeChanged { width = it.width.coerceAtLeast(1) }
            .seekSemantics(fraction, positionMs, durationMs, locked, onSeek)
            .tvSeek(positionMs, durationMs, locked, onSeek)
            .pointerInput(locked) { detectTapGestures { if (!DjLock.refuse()) onSeek((it.x / width).coerceIn(0f, 1f)) } }
            .pointerInput(locked) {
                if (locked) return@pointerInput
                detectHorizontalDragGestures(
                    onDragStart = { dragging = (it.x / width).coerceIn(0f, 1f) },
                    onDragEnd = { if (dragging >= 0f) onSeek(dragging); dragging = -1f },
                    onDragCancel = { dragging = -1f },
                ) { change, _ -> dragging = (change.position.x / width).coerceIn(0f, 1f) }
            },
        contentAlignment = Alignment.CenterStart,
    ) {
        val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
        Canvas(Modifier.fillMaxWidth().ownSheet().height(Se.Size.SeekWaveSwing * 2 + Se.Size.SeekBar)) {
            // The line runs from the reading side, as it did before it was drawn.
            val at = if (dragging >= 0f) dragging else if (moving) glided else fraction
            scale(if (rtl) -1f else 1f, 1f) { seekWaveLine(at, Se.Accent, Se.Track, roll) }
        }
    }
}

/** The panel's colours when the user switched the glows off are a theme's without gradients. */
@Composable
private fun panelTheme(): Pal = if (Settings.gradients.value) Themes.now else Themes.now.copy(gradients = false)

@Composable
private fun onPanel(want: Color, least: Float, wash: Float = 0f): Color {
    val fill = underBar(want, theme = panelTheme(), strong = Se.Glow.PanelStrength)
    return held(want, Se.Base, mix(fill, Se.Accent, wash), least)
}

/**
 * The panel along the bottom of the player: the transport, a hairline, and a row of cells: what the player shows instead of the
 * cover (`mode`: 1 the lyrics, 3 the visualizer, 2 the queue) and the song's own menu. It has the same height in every view, and
 * its colour runs under the system's bar. `queue`: whether the queue has a cell (not where it stands beside the player).
 */
@Composable
fun PlayerPanel(at: PlayerNow, controller: MediaController?, low: Boolean, queue: Boolean, playFocus: FocusRequester, menu: (() -> Unit)?, show: (Int) -> Unit) {
    val tick = tickHaptic()
    val quiet = onPanel(Se.Secondary, 3f)
    val plain = onPanel(Se.Primary, 4.5f)
    // A switched-on icon stands on its own wash of the accent.
    val lit = onPanel(Se.Accent, 3f, Se.Tint.On)
    val line = Se.Primary.copy(alpha = Se.Tint.Edge)
    Column(
        Modifier.fillMaxWidth().background(Se.Overlay).playerFill(at.playing, theme = panelTheme(), strong = Se.Glow.PanelStrength).edge(top = true)
            .windowInsetsPadding(WindowInsets.navigationBars.only(WindowInsetsSides.Bottom)),
    ) {
        Row(Modifier.fillMaxWidth().height(if (low) Se.Size.Bar else Se.Size.Transport).padding(horizontal = if (low) Se.xs else Se.m), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
            val locked = DjLock.on()
            IconButton(Ph.SHUFFLE, tr("Shuffle"), if (at.shuffle) lit else quiet, on = at.shuffle && !locked, enabled = !locked, why = DjLock.why()) { if (!DjLock.refuse()) controller?.let { it.shuffleModeEnabled = !it.shuffleModeEnabled } }
            IconButton(Ph.SKIP_BACK, tr("Previous"), plain, enabled = !locked, why = DjLock.why()) { if (!DjLock.refuse()) { tick(); controller?.seekToPrevious() } }
            val playLocked = DjLock.playPauseLocked()
            val source = remember { MutableInteractionSource() }
            val says = if (at.playing) tr("Pause") else tr("Play")
            Box(
                Modifier.gives(source, !playLocked).size(Se.Size.Bar).focusRequester(playFocus)
                    .semantics { contentDescription = says; if (playLocked) { disabled(); stateDescription = DjLock.why() } }
                    .clickable(interactionSource = source, indication = if (playLocked && !Tv.on.value) null else LocalIndication.current, onClickLabel = says) {
                        if (!DjLock.refusePlayPause()) controller?.let { if (it.isPlaying) it.pause() else it.play() }
                    },
                contentAlignment = Alignment.Center,
            ) { FadingIcon(if (at.playing) Ph.PAUSE else Ph.PLAY, if (playLocked) Se.Disabled else onPanel(Se.Accent, 3f), Se.xxl) }
            IconButton(Ph.SKIP_FORWARD, tr("Next"), plain, enabled = !locked, why = DjLock.why()) { if (!DjLock.refuse()) { tick(); controller?.seekToNext() } }
            IconButton(
                if (at.repeat == Player.REPEAT_MODE_ONE) Ph.REPEAT_ONCE else Ph.REPEAT, tr("Repeat"), if (at.repeat == Player.REPEAT_MODE_OFF) quiet else lit,
                on = !locked && at.repeat != Player.REPEAT_MODE_OFF, enabled = !locked, why = DjLock.why(),
            ) {
                if (!DjLock.refuse()) controller?.let { it.repeatMode = when (it.repeatMode) { Player.REPEAT_MODE_OFF -> Player.REPEAT_MODE_ALL; Player.REPEAT_MODE_ALL -> Player.REPEAT_MODE_ONE; else -> Player.REPEAT_MODE_OFF } }
            }
        }
        Box(Modifier.fillMaxWidth().height(Se.Size.Hairline).background(line))
        Row(Modifier.fillMaxWidth().height(if (low) Se.Size.ActionBar else Se.Size.PanelCell)) {
            @Composable
            fun Cell(glyph: Char, says: String, kind: Int) = Box(Modifier.weight(1f).fillMaxHeight()) {
                IconButton(glyph, if (at.mode == kind) tr("Show the cover") else says, if (at.mode == kind) lit else quiet, on = at.mode == kind, cell = true) { show(kind) }
            }
            @Composable
            fun Between() = Box(Modifier.width(Se.Size.Hairline).fillMaxHeight().background(line))
            Cell(Ph.QUOTES, tr("Show the lyrics"), 1)
            Between()
            Cell(Ph.CHART_BAR, tr("Show the visualizer"), 3)
            Between()
            if (queue) { Cell(Ph.QUEUE, tr("Show the queue"), 2); Between() }
            // A station has no menu: its cell stays, so that nothing moves.
            Box(Modifier.weight(1f).fillMaxHeight()) { IconButton(Ph.DOTS_THREE, tr("More"), quiet, enabled = menu != null, cell = true) { menu?.invoke() } }
        }
    }
}
