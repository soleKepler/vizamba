package com.vizamba.app

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PointMode
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import kotlin.math.sin

/** What a box is filled with, from its start to its end, and the colour of what lies on it. */
data class BoxInks(val from: Color, val to: Color, val words: Color)

/**
 * The fill of a box of `colour` over `base` and the words for it: white or black, whichever reads better. Where one end of the
 * fill would be too close to the words, both ends draw together until they are read everywhere (4.5 : 1).
 */
fun boxInks(base: Color, colour: Color): BoxInks {
    var from = mix(base, colour, Se.Plate.Dim)
    var to = colour
    val middle = mix(from, to, 0.5f)
    // Of pure white and pure black, one always reaches the ratio on any colour.
    val words = if (contrast(Color.White, middle) >= contrast(Color.Black, middle)) Color.White else Color.Black
    repeat(12) {
        if (contrast(words, from) >= Se.Plate.Words && contrast(words, to) >= Se.Plate.Words) return BoxInks(from, to, words)
        from = mix(from, middle, 0.25f)
        to = mix(to, middle, 0.25f)
    }
    return BoxInks(middle, middle, words)
}

/** The top corners of a card as wide as the screen: none in a sharp theme, larger than a control's in the others. */
fun cardTopFor(soft: Float): Float = if (soft <= 0f) 0f else Se.xs.value + soft * 2f

fun cardTop(): Dp = cardTopFor(Themes.now.soft.value).dp

/** The colour of the words and icons where they lie on a name box; null elsewhere. Icon buttons and links take it. */
val LocalInk = compositionLocalOf<Color?> { null }

/** A theme whose borders are heavy keeps its solid lines and has no dots. */
private fun heavyTheme() = Themes.now.heavy

/** Gradients off, here or in the theme: one flat colour. */
private fun flatLook() = !Settings.gradients.value || !Themes.now.gradients

fun placeInks(accent: Color, ground: Color): BoxInks {
    val to = mix(ground, accent, Se.Plate.PlaceTo)
    return BoxInks(mix(ground, accent, Se.Plate.PlaceFrom), to, held(accent, ground, to, Se.Plate.Words))
}

/** Lays the box's colour and dots behind what it is on. `live`: the dots shine as a soft wave passes, while Animations are on. */
fun Modifier.nameBoxFill(inks: BoxInks, shape: Shape = RectangleShape, live: Boolean = false, dot: Color = Color.White): Modifier = composed {
    val flat = flatLook()
    val heavy = heavyTheme()
    val moving = live && !flat && !heavy && moves()
    var time by remember { mutableFloatStateOf(0f) }
    val covered = LocalCovered.current
    LaunchedEffect(moving) { if (moving) drifts(Se.Plate.FrameMillis, covered) { time = flowSwing(it / 1e9 * Se.Plate.Twinkle, Se.FlowField.Turn) } }
    val lined = if (heavy) Modifier.border(Se.Size.Hairline, Se.Strong, shape) else Modifier
    val rtl = androidx.compose.ui.platform.LocalLayoutDirection.current == LayoutDirection.Rtl
    this.clip(shape).keptDrawing(key = { listOf(inks, dot, flat, heavy, rtl, if (moving) time else 0f) }) {
        if (flat) drawRect(inks.to)
        else {
            val ends = if (rtl) listOf(inks.to, inks.from) else listOf(inks.from, inks.to)
            drawRect(Brush.horizontalGradient(ends))
            if (!heavy) dots(if (moving) time else 0f, dot, rtl)
        }
    }.then(lined)
}

/** A number from 0 to 1 that is the dot's own, so the dots do not shine all together. */
private fun own(col: Int, row: Int): Float = (((col * 73_856_093) xor (row * 19_349_663)) and 1023) / 1024f

/** The checker of dots, brighter away from where the words start. Dots of about the same brightness are drawn in one go. */
private fun DrawScope.dots(time: Float, colour: Color, rtl: Boolean) {
    val cell = Se.Plate.Cell.toPx()
    val side = Se.Plate.Dot.toPx()
    val levels = List(Se.Plate.Levels) { ArrayList<Offset>() }
    for (row in 0 until (size.height / cell).toInt()) {
        for (col in row % 2 until (size.width / cell).toInt() step 2) {
            val x = (col + 0.5f) * cell
            val y = (row + 0.5f) * cell
            val across = x / size.width
            val along = (across + y / size.height) / 2f
            val shine = 0.5f + 0.5f * sin(time - across * 2f * Math.PI.toFloat() + own(col, row) * Se.Plate.Scatter)
            val level = (along * shine * Se.Plate.Levels).toInt().coerceAtMost(Se.Plate.Levels - 1)
            levels[level].add(Offset(if (rtl) size.width - x else x, y))
        }
    }
    levels.forEachIndexed { i, points ->
        if (points.isNotEmpty()) drawPoints(points, PointMode.Points, colour.copy(alpha = Se.Plate.Lift * (i + 0.5f) / Se.Plate.Levels), strokeWidth = side)
    }
}

/** `goal` once `shown` has come within two steps of 255 of it, else `shown`. */
internal fun settledOn(shown: Color, goal: Color): Color {
    val near = 2.5f / 255f
    return if (kotlin.math.abs(shown.red - goal.red) < near && kotlin.math.abs(shown.green - goal.green) < near && kotlin.math.abs(shown.blue - goal.blue) < near) goal else shown
}

/** What a box is coloured with: `colour` as it blends to its next value, or the grey of an empty tile while there is none. */
@Composable
fun boxInksOf(colour: Color?): BoxInks {
    val shown by animateColorAsState(colour ?: Se.Track, seTween(Se.Motion.Accent), label = "box")
    // A fade ends a rounding step beside its colour, and on a colour white and black read alike that step would choose the words:
    // the same cover would have white words on one page and black ones on another. So a settled box takes the colour itself.
    val settled = settledOn(shown, colour ?: Se.Track)
    return remember(settled, Themes.now) { boxInks(Se.Base, settled) }
}

/** Gives what lies on a box its colour: words, icon buttons, links, the press wash and the ring of the focus. */
@Composable
fun OnBox(inks: BoxInks, content: @Composable () -> Unit) {
    val press = remember(inks.words) { PressIndication(onFill = false, ink = inks.words) }
    CompositionLocalProvider(LocalInk provides inks.words, LocalIndication provides press, content = content)
}

/**
 * The box: the name first, a line (and another) under it, and its actions as icons at its end, or `under` the words on a tall one.
 * The name has priority: it takes `lines` lines and then "…"; the actions never leave.
 */
@Composable
fun NameBox(
    name: String,
    line: String,
    colour: Color?,
    modifier: Modifier = Modifier,
    more: String = "",
    shape: Shape = RectangleShape,
    style: TextStyle = Se.Title,
    lineStyle: TextStyle = Se.Body,
    least: Dp = Se.Size.NameBox,
    lines: Int = 1,
    live: Boolean = false,
    under: Boolean = false,
    nameGo: (() -> Unit)? = null,
    lineGo: (() -> Unit)? = null,
    mark: (@Composable () -> Unit)? = null,
    /** False where the fill is drawn by what the box lies in. */
    filled: Boolean = true,
    actions: @Composable RowScope.() -> Unit = {},
) {
    val inks = boxInksOf(colour)
    OnBox(inks) {
        val words: @Composable (Modifier) -> Unit = { m ->
            Column(m) {
                if (lines == 1) Link(name, style.copy(color = inks.words), nameGo)
                else androidx.compose.material3.Text(name, style = style.copy(color = inks.words), maxLines = lines, overflow = TextOverflow.Ellipsis)
                if (line.isNotEmpty() || mark != null) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Se.xs)) {
                    if (line.isNotEmpty()) Link(line, lineStyle.copy(color = inks.words), lineGo, Modifier.weight(1f, fill = false))
                    mark?.invoke()
                }
                if (more.isNotEmpty()) androidx.compose.material3.Text(more, style = Se.Caption.copy(color = inks.words), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        val fill = if (filled) modifier.nameBoxFill(inks, shape, live) else modifier
        if (under) Column(fill.padding(start = Se.m, end = Se.xs, top = Se.m, bottom = Se.xs), verticalArrangement = Arrangement.SpaceBetween) {
            words(Modifier.fillMaxWidth().padding(end = Se.xs))
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(Se.xs, Alignment.End), verticalAlignment = Alignment.CenterVertically, content = actions)
        }
        else Row(fill.heightIn(min = least).padding(start = Se.m, end = Se.xs, top = Se.xs, bottom = Se.xs), verticalAlignment = Alignment.CenterVertically) {
            words(Modifier.weight(1f).padding(end = Se.xs))
            Row(horizontalArrangement = Arrangement.spacedBy(Se.xs), verticalAlignment = Alignment.CenterVertically, content = actions)
        }
    }
}

/**
 * A square picture with its box beside it, `height` high at least: large text makes the box taller and the picture with it (it
 * keeps its width and is cut evenly at the sides of what it shows).
 */
@Composable
fun PictureAndBox(height: Dp, modifier: Modifier = Modifier, picture: @Composable () -> Unit, box: @Composable () -> Unit) {
    Layout({
        Box { picture() }
        Box(propagateMinConstraints = true) { box() }
    }, modifier.fillMaxWidth()) { parts, room ->
        val side = height.roundToPx()
        val words = parts[1].measure(Constraints(minWidth = (room.maxWidth - side).coerceAtLeast(0), maxWidth = (room.maxWidth - side).coerceAtLeast(0), minHeight = side))
        val art = parts[0].measure(Constraints.fixed(side, words.height))
        layout(room.maxWidth, words.height) {
            art.placeRelative(0, 0)
            words.placeRelative(side, 0)
        }
    }
}

/** The shape of a card as wide as the page: rounded at the top only. */
fun fullCardShape(): Shape = cardTop().let { RoundedCornerShape(topStart = it, topEnd = it) }
