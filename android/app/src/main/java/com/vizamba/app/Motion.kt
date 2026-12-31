package com.vizamba.app

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.Easing
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.IndicationNodeFactory
import androidx.compose.foundation.interaction.FocusInteraction
import androidx.compose.foundation.interaction.HoverInteraction
import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.foundation.interaction.PressInteraction
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.unit.dp
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.ContentDrawScope
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.node.DelegatableNode
import androidx.compose.ui.node.DrawModifierNode
import androidx.compose.ui.platform.LocalDensity
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/** Appearing and settling; what leaves uses [SeIn]. */
val SeOut = CubicBezierEasing(.1f, .9f, .2f, 1f)
val SeIn = CubicBezierEasing(.4f, 0f, 1f, 1f)
/** Snappy, both ways: a button coming back from a press (`Curve::Standard` on the computer). */
val SeStandard = CubicBezierEasing(.2f, 0f, 0f, 1f)

/** How long a movement of `ms` takes: nothing when either switch is off. (Compose applies the system's scale to the time itself.) */
fun motionMillis(ms: Int, ours: Boolean, system: Float): Int = if (ours && system > 0f) ms else 0

/** Do things move? A plain read of state, so that gestures, drawing and effects outside composition can ask too. */
fun moves(): Boolean = motionMillis(1, Settings.animations.value, Settings.systemScale.floatValue) > 0

@Composable
fun motionOn(): Boolean = moves()

/** A tween over `ms`, or at once. For the places a composable cannot be called from (`transitionSpec`, effects, gestures). */
fun <T> tweenFor(ms: Int, on: Boolean, easing: Easing = SeOut): FiniteAnimationSpec<T> = if (on) tween(ms, easing = easing) else snap()

@Composable
fun <T> seTween(ms: Int, easing: Easing = SeOut): FiniteAnimationSpec<T> = tweenFor(ms, motionOn(), easing)

/** A colour that blends to its next value (`motion.hover`); another theme takes over at once. */
@Composable
fun blended(color: Color): Color = key(Themes.now) { animateColorAsState(color, seTween(Se.Motion.Hover), label = "blend").value }

private class Holder<T>(var value: T)

@Composable
fun Modifier.gives(source: InteractionSource, enabled: Boolean = true): Modifier {
    val on = motionOn() && enabled
    val given = remember(source) { Animatable(0f) }
    LaunchedEffect(source, on) {
        given.snapTo(0f)
        var presses = 0
        var back: Job? = null
        source.interactions.collect {
            when (it) {
                is PressInteraction.Press -> presses++
                is PressInteraction.Release, is PressInteraction.Cancel -> presses--
                else -> return@collect
            }
            back?.cancel()
            if (presses > 0) given.snapTo(1f) else back = launch { given.animateTo(0f, tweenFor(Se.Motion.Button, on, SeStandard)) }
        }
    }
    return graphicsLayer {
        val scale = if (on) 1f - (1f - Se.Motion.PressScale) * given.value else 1f
        scaleX = scale
        scaleY = scale
    }
}

/**
 * What arrives fades in and rises `Se.xs` into place each time `key` changes; only the new one moves, so nothing under it is
 * composed twice. What is there first stands still, unless `first`.
 */
@Composable
fun Modifier.arriving(key: Any?, ms: Int = Se.Motion.Page, first: Boolean = false, page: Boolean = false): Modifier {
    val on = motionOn()
    val seen = remember { Holder(key) }
    val shown = remember(key) { Animatable(if (on && (first || seen.value != key)) Se.Motion.PopupFrom else 1f) }
    // (Nothing to move, nothing to ask frames for.)
    LaunchedEffect(key, on) { seen.value = key; if (shown.value != 1f) shown.animateTo(1f, tweenFor(ms, on)) }
    val rise = with(LocalDensity.current) { Se.xs.toPx() }
    return graphicsLayer {
        alpha = shown.value
        translationY = (1f - shown.value) * rise
        // A whole page is faded piece by piece: as one picture it would first be drawn beside the screen, too slow for the frames it has.
        if (page) compositingStrategy = androidx.compose.ui.graphics.CompositingStrategy.ModulateAlpha
    }
}

/** Keeps what was last there while it leaves (`motion.leave`): `live` is false then, and the content must take no touches. */
@Composable
fun <T : Any> Passing(value: T?, content: @Composable (T, Boolean) -> Unit) {
    val held = remember { Holder<T?>(null) }
    if (value != null) held.value = value
    val on = motionOn()
    val rise = with(LocalDensity.current) { Se.xs.roundToPx() }
    AnimatedVisibility(
        value != null,
        enter = fadeIn(tweenFor(Se.Motion.Enter, on), Se.Motion.PopupFrom) + slideInVertically(tweenFor(Se.Motion.Enter, on)) { rise },
        exit = fadeOut(tweenFor(Se.Motion.Leave, on, SeIn)) + slideOutVertically(tweenFor(Se.Motion.Leave, on, SeIn)) { rise },
    ) { (value ?: held.value)?.let { content(it, value != null) } }
}

/** A row of a list that closes its gaps: what comes fades in, what goes fades out, the others slide (`slide` false: at once). */
@Composable
fun LazyItemScope.rowMotion(slide: Boolean = true): Modifier {
    val on = motionOn()
    return Modifier.animateItem(
        fadeInSpec = if (on) tween(Se.Motion.Enter, easing = SeOut) else null,
        placementSpec = if (on && slide) tween(Se.Motion.Page, easing = SeOut) else null,
        fadeOutSpec = if (on) tween(Se.Motion.Leave, easing = SeIn) else null,
    )
}

/** How many covers, at most three, stand side by side in `room` without touching. */
fun coversIn(room: Float, cover: Float, gap: Float): Int = ((room + gap) / (cover + gap)).toInt().coerceIn(0, 3)

/** A key for each of `ids` that stays with it when others come or go, and is its own even when one is there twice. */
fun occurrenceKeys(ids: List<String>): List<String> {
    val seen = HashMap<String, Int>()
    return ids.map { id -> val n = (seen[id] ?: 0) + 1; seen[id] = n; "$id#$n" }
}

/**
 * How something pressed shows it: there at once, gone over `motion.hover`. A keyboard's or a pointer's focus shows fainter.
 * On an accent fill (`onFill`) it is a shade of the theme's base with the theme's corner, because an accent wash would not
 * be seen there. On a name box it is the box's own `ink`.
 */
class PressIndication(private val onFill: Boolean, private val ink: Color? = null, private val card: Boolean = false) : IndicationNodeFactory {
    override fun create(interactionSource: InteractionSource): DelegatableNode = PressNode(interactionSource, onFill, ink, card)
    override fun equals(other: Any?) = other === this
    override fun hashCode() = if (onFill) 1 else 0
}

val PressWash = PressIndication(onFill = false)
/** A card of a list, whose corners are those of a large picture. */
val CardWash = PressIndication(onFill = false, card = true)
/** What is filled with the accent: primary buttons and a switch that is on. */
val PressShade = PressIndication(onFill = true)

private class PressNode(private val source: InteractionSource, private val onFill: Boolean, private val ink: Color?, private val card: Boolean) : Modifier.Node(), DrawModifierNode {
    private val shown = Animatable(0f)
    private var focused by androidx.compose.runtime.mutableStateOf(false)

    override fun onAttach() {
        coroutineScope.launch {
            // A row that is used again for another one starts without the last one's wash.
            shown.snapTo(0f)
            var presses = 0
            var resting = 0
            var fade: Job? = null
            source.interactions.collect {
                when (it) {
                    is PressInteraction.Press -> presses++
                    is PressInteraction.Release, is PressInteraction.Cancel -> presses--
                    is FocusInteraction.Focus -> { resting++; focused = true }
                    is HoverInteraction.Enter -> resting++
                    is FocusInteraction.Unfocus -> { resting--; focused = false }
                    is HoverInteraction.Exit -> resting--
                }
                val goal = if (presses > 0) { if (onFill) Se.Tint.Pressed else Se.Tint.Hover } else if (resting > 0) Se.Tint.Current else 0f
                fade?.cancel()
                // Darkening is done here and not later, so that a tap shorter than a frame is still seen.
                if (goal >= shown.value) shown.snapTo(goal) else fade = launch { shown.animateTo(goal, tweenFor(Se.Motion.Hover, moves())) }
            }
        }
    }

    override fun ContentDrawScope.draw() {
        drawContent()
        // (A card is rounded a little more than a control: `coverShape`.)
        val corner = Themes.now.soft.let { if (card && it > 0.dp) it + Se.xxs else it }.toPx()
        if (shown.value > 0f) drawRoundRect((ink ?: if (onFill) Se.Base else Se.Accent).copy(alpha = shown.value), cornerRadius = CornerRadius(corner))
        if (focused) {
            // A television's ring lies inside what is focused (rows reach the screen's edge); a keyboard's stands off it.
            val stroke = (if (Tv.on.value) Se.Size.TvRing else Se.Size.Rail).toPx()
            val out = if (Tv.on.value) -stroke / 2 else Se.Size.Rail.toPx() + stroke / 2
            val radius = if (corner > 0f) corner + out else 0f
            drawRoundRect(ink ?: Se.Accent, androidx.compose.ui.geometry.Offset(-out, -out), androidx.compose.ui.geometry.Size(size.width + 2 * out, size.height + 2 * out), CornerRadius(radius), style = androidx.compose.ui.graphics.drawscope.Stroke(stroke))
        }
    }
}
