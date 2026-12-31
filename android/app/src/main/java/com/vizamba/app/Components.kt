package com.vizamba.app

import android.view.HapticFeedbackConstants
import android.view.View
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.media3.session.MediaController
import kotlinx.coroutines.launch
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlin.math.sin

object Haptics {
    fun tick(view: View) { if (Settings.haptics.value) view.performHapticFeedback(HapticFeedbackConstants.CONTEXT_CLICK) }
    fun hold(view: View) { if (Settings.haptics.value) view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS) }
}

/** A light tick, for play, skip, favourite and switches. */
@Composable
fun tickHaptic(): () -> Unit {
    val view = LocalView.current
    return { Haptics.tick(view) }
}

/** A heavier one, for a long press and the start of a drag. */
@Composable
fun holdHaptic(): () -> Unit {
    val view = LocalView.current
    return { Haptics.hold(view) }
}

/** Three bars that move while the song plays and stand while it is paused: the playing row is never marked by colour alone. */
@Composable
fun PlayingBars(playing: Boolean, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val still = remember { android.provider.Settings.Global.getFloat(context.contentResolver, android.provider.Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f }
    var turn by remember { androidx.compose.runtime.mutableFloatStateOf(1f) }
    val covered = LocalCovered.current
    LaunchedEffect(playing, still) {
        if (playing && !still) beats(Se.Motion.QuickBeat) { if (!covered()) turn = (it / 1_000_000L % Se.Motion.Bars) / Se.Motion.Bars.toFloat() * 2f * Math.PI.toFloat() } else turn = 1f
    }
    val words = tr("Playing")
    Canvas(modifier.size(Se.Size.PlayingBars).ownSheet().semantics { contentDescription = words }) {
        val t = turn
        val wide = size.width / 5f
        for (i in 0..2) {
            val tall = size.height * (0.35f + 0.65f * abs(sin(t + i * 2.1f)))
            drawRect(Se.Accent, Offset(i * wide * 2f, size.height - tall), Size(wide, tall))
        }
    }
}

/** What a swipe on a row does, and the sign shown under the finger while it does it. */
data class SwipeAction(val glyph: Char, val words: String, val run: () -> Unit)

@Composable
fun SwipeRow(right: SwipeAction?, left: SwipeAction?, shape: androidx.compose.ui.graphics.Shape = androidx.compose.ui.graphics.RectangleShape, content: @Composable () -> Unit) {
    val offset = remember { Animatable(0f) }
    val scope = rememberCoroutineScope()
    val reach = with(LocalDensity.current) { Se.Size.SwipeReach.toPx() }
    val tick = holdHaptic()
    val toRight by rememberUpdatedState(right)
    val toLeft by rememberUpdatedState(left)
    val pull by rememberUpdatedState(tick)
    val start = with(LocalDensity.current) { Se.Size.SwipeStart.toPx() }
    Box(Modifier.fillMaxWidth().pointerInput(Unit) {
        var past = false
        // (A row keeps the swipe to itself also where it does nothing, so the page is not swiped by it.)
        sideSwipes(start, { true }, { to ->
            val x = to.coerceIn(if (toLeft != null) -reach * 1.25f else 0f, if (toRight != null) reach * 1.25f else 0f)
            val now = abs(x) >= reach
            if (now && !past) pull()
            past = now
            scope.launch { offset.snapTo(x) }
        }) { end ->
            past = false
            if (end != null && swipeCounts(end.x, end.y, reach)) (if (end.x > 0) toRight else toLeft)?.run?.invoke()
            scope.launch { offset.animateTo(0f, tweenFor(Se.Motion.State, moves(), androidx.compose.animation.core.FastOutSlowInEasing)) }
        }
    }) {
        val at = offset.value
        if (at != 0f) {
            val action = if (at > 0f) right else left
            val armed = abs(at) >= reach
            Box(
                Modifier.matchParentSize().background(Se.Accent.copy(alpha = if (armed) Se.Tint.On else Se.Tint.Current), shape).padding(horizontal = Se.l),
                contentAlignment = if (at > 0f) Alignment.CenterStart else Alignment.CenterEnd,
            ) { action?.let { Icon(it.glyph, if (armed) Se.Accent else Se.Secondary, Se.l) } }
        }
        Box(Modifier.offset { IntOffset(offset.value.roundToInt(), 0) }.then(if (at != 0f) Modifier.background(Se.Base, shape) else Modifier)) { content() }
    }
}

/** Adds a song to the end of the queue, as the song menu does (a lone song starts). */
fun addToQueue(controller: MediaController, song: Song) {
    if (DjLock.refuse()) return
    controller.addMediaItem(mediaItemOf(song))
    if (controller.mediaItemCount == 1) { controller.prepare(); controller.play() }
    Say.it(tr("Added to the queue"), NoticeKind.Done)
}

/** The first queue entry of the song menu, for the right swipe: in a party what the DJ allows; null where the menu offers nothing. */
fun queueSwipe(song: Song, controller: MediaController?): SwipeAction? {
    val level = if (isLocal(song.id)) null else PartyFollow.level()
    return when {
        level == "add" -> SwipeAction(Ph.QUEUE, tr("Add to the DJ's queue")) { PartyFollow.forDj(song) }
        level == "suggest" -> SwipeAction(Ph.SHARE_NETWORK, tr("Suggest to the DJ")) { PartyFollow.forDj(song) }
        controller != null && PartyFollow.level() == null -> SwipeAction(Ph.QUEUE, tr("Add to the queue")) { addToQueue(controller, song) }
        else -> null
    }
}

/**
 * The system's bars of `window` as the app's theme wants them: its icons dark on a light theme and light on a dark one, whatever the
 * phone's own light or dark mode, and no strip of the system's own under its buttons.
 */
fun themedBars(window: android.view.Window) {
    val bars = androidx.core.view.WindowCompat.getInsetsController(window, window.decorView)
    bars.isAppearanceLightStatusBars = Themes.now.light
    bars.isAppearanceLightNavigationBars = Themes.now.light
    if (android.os.Build.VERSION.SDK_INT >= 29) window.isNavigationBarContrastEnforced = false
}

/** First in every bottom sheet: a sheet is a window of its own, and its system bars follow the phone's mode unless told (a white strip under a dark sheet). */
@Composable
fun SheetBars() {
    val view = androidx.compose.ui.platform.LocalView.current
    val light = Themes.now.light
    androidx.compose.runtime.LaunchedEffect(view, light) { (view.parent as? androidx.compose.ui.window.DialogWindowProvider)?.window?.let(::themedBars) }
}

fun sheetShape() = RoundedCornerShape(topStart = Themes.now.soft, topEnd = Themes.now.soft)

/** True when a page is tall and narrow enough for a centred hero; a wide or low one keeps the picture beside the name. */
@Composable
fun tallPage(): Boolean = LocalPageW.current < Bp.Rail && LocalConfiguration.current.screenHeightDp >= 560

fun Modifier.accentWash(): Modifier = this.drawBehind {
    if (Settings.gradients.value && Themes.now.gradients) drawRect(Brush.linearGradient(listOf(Se.Accent.copy(alpha = Se.Tint.HeaderRise), Se.Accent.copy(alpha = Se.Tint.Current))))
    else drawRect(Se.Accent.copy(alpha = Se.Tint.Current))
}
