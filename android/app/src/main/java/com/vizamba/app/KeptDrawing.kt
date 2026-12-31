package com.vizamba.app

import android.os.SystemClock
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.layer.CompositingStrategy
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.IntSize
import kotlinx.coroutines.delay
import kotlin.math.ceil

/** How long to wait at `now` until the next whole `every`: everything that moves for looks lands on the same frames. */
fun untilBeat(now: Long, every: Long): Long = every - now % every

/** Calls [each] with the frame's time about once every `every` ms, for as long as it is not cancelled. The frame clock stops with the screen. */
suspend fun beats(every: Long, each: (Long) -> Unit): Nothing {
    while (true) {
        delay(untilBeat(SystemClock.uptimeMillis(), every))
        withFrameNanos(each)
    }
}

/** A clock that stands still while it is held and then goes on from there, so that nothing jumps. */
class Held {
    private var lost = 0L
    private var since: Long? = null

    /** The time at `now`; null while `held`. */
    fun at(now: Long, held: Boolean): Long? {
        if (held) { if (since == null) since = now; return null }
        since?.let { lost += now - it }
        since = null
        return now - lost
    }
}

/** Whether what is asked lies unseen under a player that fills the screen; what moves for looks rests there. */
val LocalCovered = staticCompositionLocalOf<() -> Boolean> { { false } }

/** [beats] for soft colours that only drift: they rest while a list moves, whose frames then have the phone to themselves, and while `covered`. */
suspend fun drifts(every: Long, covered: () -> Boolean, each: (Long) -> Unit): Nothing {
    val held = Held()
    beats(every) { held.at(it, ListMotion.moving.value || covered())?.let(each) }
}

/**
 * A sheet of its own for something that moves by itself. Android draws the whole sheet again that anything on it changed on, and the
 * page is one sheet: without this a wave of a few dp costs a full screen for every picture.
 */
fun Modifier.ownSheet(): Modifier = graphicsLayer { }

/** The side of a picture `shrink` times smaller than `whole`, rounded up so that it covers all of it. */
fun shrunk(whole: Float, shrink: Int): Int = ceil(whole / shrink).toInt().coerceAtLeast(1)

private class LastDrawn { var key: Any? = null; var size = Size.Unspecified }

/**
 * Lays what [paint] draws behind what this is on, as a picture that is kept: it is only drawn anew when [key] or the size changes, and
 * a page that scrolls just moves it. [paint] is given the whole size, and draws `shrink` times smaller (for soft pictures, which are
 * then spread out again). [key] has to hold everything [paint] goes by: what only [paint] reads is not noticed.
 */
fun Modifier.keptDrawing(shrink: Int = 1, key: () -> Any, paint: DrawScope.(Size) -> Unit): Modifier = composed {
    val layer = rememberGraphicsLayer()
    val kept = remember { LastDrawn() }
    ownSheet().drawBehind {
        val now = key()
        if (size.width < 1f || size.height < 1f) return@drawBehind
        val whole = size
        if (kept.key != now || kept.size != whole) {
            layer.compositingStrategy = CompositingStrategy.Offscreen
            // (The density by value: given this scope itself, the picture's own scope would ask itself for it without end.)
            layer.record(Density(density, fontScale), layoutDirection, IntSize(shrunk(whole.width, shrink), shrunk(whole.height, shrink))) { paint(whole) }
            kept.key = now
            kept.size = whole
        }
        if (shrink == 1) drawLayer(layer) else clipRect { scale(shrink.toFloat(), Offset.Zero) { drawLayer(layer) } }
    }
}
