package com.vizamba.app

import android.graphics.Paint
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import kotlin.math.exp
import kotlin.math.sin

/**
 * How lit the point ([u], [v]) of a tile (0 to 1 each way, from its top left) is at [at] of a loop, 0 to 1: a soft diagonal
 * wave with a slight bend. The same as the computer's (`shimmer.rs`).
 */
fun dotWave(u: Float, v: Float, at: Float): Float {
    val crest = -Se.Dots.RunIn + (1f + 2f * Se.Dots.RunIn) * at
    val along = (u + v) * 0.5f + Se.Dots.Bend * sin((u - v) * Se.Dots.BendTurns)
    val off = (along - crest) / Se.Dots.Width
    return exp(-off * off)
}

/** The dots are painted in this many strengths, so a whole tile is as many calls. */
private const val Levels = 12

/** The room the dots of one tile are sorted into, kept between frames so that none is made while it moves. */
class DotBuffer {
    internal val points = Array(Levels) { FloatArray(0) }
    internal val counts = IntArray(Levels)
    internal val paint = Paint().apply { strokeCap = Paint.Cap.SQUARE }
}

fun DrawScope.drawDotWave(buffer: DotBuffer, at: Float) {
    val pitch = Se.Dots.Pitch.toPx()
    val columns = (size.width / pitch).toInt()
    val rows = (size.height / pitch).toInt()
    val room = columns * rows * 2
    if (room == 0) return
    if (buffer.points[0].size < room) repeat(Levels) { buffer.points[it] = FloatArray(room) }
    buffer.counts.fill(0)
    for (row in 0 until rows) {
        val y = (row + 0.5f) * pitch
        for (column in 0 until columns) {
            val x = (column + 0.5f) * pitch
            val level = (dotWave(x / size.width, y / size.height, at) * (Levels - 1) + 0.5f).toInt()
            val used = buffer.counts[level]
            buffer.points[level][used] = x
            buffer.points[level][used + 1] = y
            buffer.counts[level] = used + 2
        }
    }
    buffer.paint.strokeWidth = Se.Dots.Side.toPx()
    drawIntoCanvas { canvas ->
        repeat(Levels) { level ->
            val alpha = Se.Tint.DotRest + (Se.Tint.DotLit - Se.Tint.DotRest) * level / (Levels - 1)
            buffer.paint.color = Se.Primary.copy(alpha = alpha).toArgb()
            canvas.nativeCanvas.drawPoints(buffer.points[level], 0, buffer.counts[level], buffer.paint)
        }
    }
}
