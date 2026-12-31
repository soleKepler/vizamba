package com.vizamba.app

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.AnimationVector1D
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.changedToUpIgnoreConsumed
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.LayoutDirection
import kotlinx.coroutines.launch
import kotlin.math.abs
import kotlin.math.roundToInt

/** What a finger that moved so far is doing: not clear yet, swiping sideways, or something else (scrolling), which is then left alone. */
enum class Going { Unclear, Sideways, Elsewhere }

fun going(dx: Float, dy: Float, start: Float, slop: Float): Going = when {
    abs(dx) >= start && abs(dx) >= 2 * abs(dy) -> Going.Sideways
    abs(dy) >= slop -> Going.Elsewhere
    else -> Going.Unclear
}

/** Whether letting go here does it: [reach] was passed, and the finger did not wander off up or down meanwhile. */
fun swipeCounts(x: Float, dy: Float, reach: Float): Boolean = abs(x) >= reach && abs(x) > abs(dy)

/** The place of the bar a page swipe leads to: pulled to the left the next one comes in from the right, to the right the one before; none past an end or from a page that is no place. */
fun placeBeside(shown: List<BarItem>, here: BarItem?, right: Boolean): BarItem? {
    val at = shown.indexOf(here ?: return null)
    return if (at < 0) null else shown.getOrNull(if (right) at - 1 else at + 1)
}

/**
 * The one sideways swipe of rows and pages. Nothing is taken from what lies around or inside until it is clear the finger goes
 * sideways ([going]); then [moved] hears how far (from there on), and [ended] how far it was let go, up or down too, or null when it was broken off.
 * [may] says whether a swipe to the right (true) or left leads anywhere; one that does not is left to others.
 */
suspend fun PointerInputScope.sideSwipes(start: Float, may: (Boolean) -> Boolean, moved: (Float) -> Unit, ended: (Offset?) -> Unit) = awaitEachGesture {
    // (A list that still moves takes the finger at once, before its rows hear of it: that finger stops the list.)
    val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
    if (down.isConsumed) return@awaitEachGesture
    val slop = viewConfiguration.touchSlop
    var from: Float? = null
    while (from == null) {
        val early = awaitPointerEvent(PointerEventPass.Initial).changes.firstOrNull { it.id == down.id } ?: return@awaitEachGesture
        if (early.changedToUpIgnoreConsumed()) {
            // Not far enough for a swipe, but no press either.
            if (abs(early.position.x - down.position.x) > slop) early.consume()
            return@awaitEachGesture
        }
        val event = awaitPointerEvent(PointerEventPass.Main)
        val now = event.changes.firstOrNull { it.id == down.id } ?: return@awaitEachGesture
        if (now.isConsumed || event.changes.size > 1) return@awaitEachGesture
        val d = now.position - down.position
        when (going(d.x, d.y, start, slop)) {
            Going.Elsewhere -> return@awaitEachGesture
            Going.Sideways -> { if (!may(d.x > 0)) return@awaitEachGesture; now.consume(); from = now.position.x }
            Going.Unclear -> {}
        }
    }
    var end: Offset? = null
    try {
        while (true) {
            val now = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
            if (now.isConsumed) break
            now.consume()
            val x = now.position.x - from
            if (now.changedToUpIgnoreConsumed()) { end = Offset(x, now.position.y - down.position.y); break }
            moved(x)
        }
    } finally { ended(end) }
}

/**
 * A page of the bar that can be swiped to the place beside it: it moves with the finger and bares the sign of that place, which
 * lights up once letting go leads there. [right] and [left] are the places in those directions; without both nothing is listened to.
 */
@Composable
fun PageSwipe(right: BarItem?, left: BarItem?, go: (BarItem) -> Unit, content: @Composable BoxScope.() -> Unit) {
    val offset = remember { Animatable(0f) }
    val scope = rememberCoroutineScope()
    val start = with(LocalDensity.current) { Se.Size.SwipeStart.toPx() }
    val reach = with(LocalDensity.current) { Se.Size.PageReach.toPx() }
    // The bar runs the other way in a right-to-left language.
    val ltr = LocalLayoutDirection.current == LayoutDirection.Ltr
    val toRight by rememberUpdatedState(if (ltr) right else left)
    val toLeft by rememberUpdatedState(if (ltr) left else right)
    val lead by rememberUpdatedState(go)
    val pull by rememberUpdatedState(holdHaptic())
    val slides by rememberUpdatedState(motionOn())
    Box(Modifier.fillMaxSize().then(if (right == null && left == null) Modifier else Modifier.pointerInput(Unit) {
        var past = false
        sideSwipes(start, { r -> (if (r) toRight else toLeft) != null }, { x ->
            val at = x.coerceIn(if (toLeft != null) -reach * 1.25f else 0f, if (toRight != null) reach * 1.25f else 0f)
            val now = abs(at) >= reach
            if (now && !past) pull()
            past = now
            scope.launch { offset.snapTo(at) }
        }) { end ->
            past = false
            val place = end?.takeIf { swipeCounts(it.x, it.y, reach) }?.let { if (it.x > 0) toRight else toLeft }
            scope.launch { if (place != null) offset.snapTo(0f) else offset.animateTo(0f, tweenFor(Se.Motion.State, slides, androidx.compose.animation.core.FastOutSlowInEasing)) }
            if (place != null) lead(place)
        }
    })) {
        Beside(offset, reach, { toRight }, { toLeft })
        Box(Modifier.fillMaxSize().offset { IntOffset(offset.value.roundToInt(), 0) }, content = content)
    }
}

/** What a swiped page bares at its side: the sign of the place it leads to. */
@Composable
private fun BoxScope.Beside(offset: Animatable<Float, AnimationVector1D>, reach: Float, right: () -> BarItem?, left: () -> BarItem?) {
    val at = offset.value
    if (at == 0f) return
    val armed = abs(at) >= reach
    val side = if (at > 0f) androidx.compose.ui.AbsoluteAlignment.CenterLeft else androidx.compose.ui.AbsoluteAlignment.CenterRight
    Box(
        Modifier.align(side).fillMaxHeight().width(with(LocalDensity.current) { abs(at).toDp() }).clipToBounds().background(Se.Accent.copy(alpha = if (armed) Se.Tint.On else Se.Tint.Current)),
        contentAlignment = Alignment.Center,
    ) { (if (at > 0f) right() else left())?.let { Icon(it.glyph, if (armed) Se.Accent else Se.Secondary, Se.l) } }
}
