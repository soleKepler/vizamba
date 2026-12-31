package com.vizamba.app

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.ParentDataModifier
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp

/** Where a row of a settings page stands: in the box with room around it, in the box from edge to edge, on the page itself, or as the name over a box. */
enum class RowPlace { Row, Whole, Apart, Name }

private class PlaceData(val place: RowPlace) : ParentDataModifier {
    override fun Density.modifyParentData(parentData: Any?): Any = place
}

/** Stands on the page itself, outside the boxes, and parts the box above it from the one below. */
fun Modifier.apart(): Modifier = then(PlaceData(RowPlace.Apart))

/** The name over a box. */
fun Modifier.overBox(): Modifier = then(PlaceData(RowPlace.Name))

private val LocalInBox = compositionLocalOf { false }

/** The room around a row that is pressed as a whole: inside a box its wash runs from edge to edge, so the room is the row's own. */
@Composable
fun Modifier.rowRoom(): Modifier = if (LocalInBox.current) then(PlaceData(RowPlace.Whole)).padding(horizontal = Se.m, vertical = Se.xs) else this

/** What lies over a page (a dialog) is not in the page's boxes. */
@Composable
fun OutsideBoxes(content: @Composable () -> Unit) = CompositionLocalProvider(LocalInBox provides false, content = content)

/** The rows that share a box: runs of rows with nothing apart between them. */
fun boxesOf(places: List<RowPlace>): List<IntRange> {
    val runs = mutableListOf<IntRange>()
    places.forEachIndexed { i, place ->
        if (place == RowPlace.Row || place == RowPlace.Whole) {
            if (runs.lastOrNull()?.last == i - 1 && i > 0) runs[runs.lastIndex] = runs.last().first..i else runs.add(i..i)
        }
    }
    return runs
}

/** A box as it was laid out: its top, its foot and the hairlines in it. */
private class Drawn(val top: Int, val foot: Int, val lines: List<Int>)

/**
 * Lays rows under each other and draws the boxes they share. What is `apart` stands on the page between two boxes. `strong`: the
 * clearer border of a box that wants to be seen.
 */
@Composable
fun Boxed(modifier: Modifier = Modifier, strong: Boolean = false, content: @Composable () -> Unit) {
    var drawn by remember { mutableStateOf<List<Drawn>>(emptyList()) }
    val heavy = Themes.now.frame > Se.Size.Hairline
    val edge = if (heavy) Themes.now.frame else Se.Size.Hairline
    val line = if (heavy) Se.Line else if (strong) Se.Strong else Se.Primary.copy(alpha = Se.Tint.EdgeOff)
    val face = Se.Primary.copy(alpha = Se.Tint.Surface)
    val corner = Themes.now.soft.let { if (it > 0.dp) it + Se.xxs else it }
    CompositionLocalProvider(LocalInBox provides true) {
        Layout(content, modifier.fillMaxWidth().drawBehind {
            val w = edge.toPx()
            val r = CornerRadius(corner.toPx())
            drawn.forEach { box ->
                val size = Size(size.width, (box.foot - box.top).toFloat())
                drawRoundRect(face, Offset(0f, box.top.toFloat()), size, r)
                drawRoundRect(line, Offset(w / 2, box.top + w / 2), Size(size.width - w, size.height - w), r, style = Stroke(w))
                box.lines.forEach { y -> drawRect(line, Offset(0f, y.toFloat()), Size(size.width, w)) }
            }
        }) { parts, room ->
            val gap = Se.m.roundToPx()
            val tall = Se.s.roundToPx()
            val rule = edge.roundToPx().coerceAtLeast(1)
            val round = corner
            val placed = parts.map { part ->
                val place = part.parentData as? RowPlace ?: RowPlace.Row
                val inset = if (place == RowPlace.Row) gap else 0
                place to part.measure(Constraints(maxWidth = (room.maxWidth - inset * 2).coerceAtLeast(0)))
                // A row that has nothing to show takes no place in a box.
            }.filter { (place, p) -> p.height > 0 || place == RowPlace.Apart }
            val runs = boxesOf(placed.map { it.first })
            val at = IntArray(placed.size)
            val boxes = mutableListOf<Drawn>()
            var y = 0
            var below = false
            var i = 0
            while (i < placed.size) {
                val run = runs.firstOrNull { it.first == i }
                val (place, p) = placed[i]
                // The gap to what is above; a box stands close under its name, and an empty divider only parts.
                if (below && p.height > 0) y += gap
                if (run == null) {
                    at[i] = y
                    y += p.height
                    if (p.height > 0) below = place != RowPlace.Name
                    i++
                } else {
                    val top = y
                    val lines = mutableListOf<Int>()
                    for (k in run) {
                        if (k > run.first) { lines.add(y); y += rule }
                        val (inside, row) = placed[k]
                        val pad = if (inside == RowPlace.Row) tall else 0
                        at[k] = y + pad
                        y += row.height + pad * 2
                    }
                    boxes.add(Drawn(top, y, lines))
                    below = true
                    i = run.last + 1
                }
            }
            drawn = boxes
            layout(room.maxWidth, y) {
                placed.forEachIndexed { k, (place, p) ->
                    if (place == RowPlace.Whole) {
                        // Its press wash keeps inside the box's corners.
                        val run = runs.first { k in it }
                        val shape = RoundedCornerShape(
                            topStart = if (k == run.first) round else 0.dp, topEnd = if (k == run.first) round else 0.dp,
                            bottomStart = if (k == run.last) round else 0.dp, bottomEnd = if (k == run.last) round else 0.dp,
                        )
                        p.placeRelativeWithLayer(0, at[k]) { clip = true; this.shape = shape }
                    } else p.placeRelative(if (place == RowPlace.Row) gap else 0, at[k])
                }
            }
        }
    }
}

/** Ends a box, so what follows starts another one. */
@Composable
fun BoxEnd() = androidx.compose.foundation.layout.Spacer(Modifier.apart())
