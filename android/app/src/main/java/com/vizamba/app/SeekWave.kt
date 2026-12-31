package com.vizamba.app

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.sin

/** The wave's size on the line: how wide, and how far it swings above and below it. */
data class SeekWaveSize(val width: Float, val swing: Float)

/** The size where `done` of the line is played: it grows out of the line's start. */
fun seekWaveSize(done: Float, width: Float, swing: Float): SeekWaveSize {
    val w = done.coerceIn(0f, width)
    return SeekWaveSize(w, swing * w / width)
}

/**
 * The wave's height across it (`WavePoints + 1` of them, up negative): one smooth ripple rolling towards the song's
 * place, `swing` above and below the line at `life` 1, a straight line at `life` 0. Its ends leave no corner.
 */
fun seekWaveShape(size: SeekWaveSize, phase: Float, life: Float): FloatArray = FloatArray(WavePoints + 1) { i ->
    val u = i / WavePoints.toFloat()
    val window = sin(PI.toFloat() * u)
    -size.swing * life * window * window * sin(2f * PI.toFloat() * (phase - u * Se.Wave.Cycles))
}

/** Where the roll is `dt` seconds later. It moves only while `moving`, and flattens when not. */
fun seekWaveStep(roll: SeekRoll, moving: Boolean, dt: Float): SeekRoll {
    val time = dt.coerceIn(0f, 0.1f)
    val by = time * 1000f / Se.Motion.SeekSettle
    val life = if (moving) (roll.life + by).coerceAtMost(1f) else (roll.life - by).coerceAtLeast(0f)
    if (life == 0f) return SeekRoll()
    return SeekRoll((roll.phase + time * 1000f / Se.Motion.SeekRoll) % 1f, life)
}

data class SeekRoll(val phase: Float = 0f, val life: Float = 0f)

const val WavePoints = 80

/**
 * Where the line's end is drawn, one frame (`dt` seconds) after `shown`. The song's place (`target`) is only read a few
 * times a second, so the line moves on by itself at `rate` (of its length a second) and leans towards each reading. A big
 * difference is a seek or another song: it goes straight there. With no `rate` it is where the song is.
 */
fun seekGlide(shown: Float, target: Float, rate: Float, dt: Float): Float {
    if (rate <= 0f || abs(target - shown) > rate * Se.Motion.SeekSnap / 1000f) return target
    var next = shown + rate * dt
    next += (target - next) * (dt * 1000f / Se.Motion.SeekCatch).coerceAtMost(1f)
    return next.coerceAtMost(target + rate * Se.Motion.SeekLead / 1000f).coerceAtLeast(shown).coerceAtMost(1f)
}

/** The line across the whole canvas, played up to `fraction`: the played part ends in the wave, the rest is straight. */
fun DrawScope.seekWaveLine(fraction: Float, accent: Color, track: Color, roll: SeekRoll) {
    val thick = Se.Size.SeekBar.toPx()
    val y = size.height / 2
    val done = size.width * fraction.coerceIn(0f, 1f)
    val wave = seekWaveSize(done, Se.Size.SeekWave.toPx(), Se.Size.SeekWaveSwing.toPx())
    drawRect(track, Offset(done, y - thick / 2), Size(size.width - done, thick))
    if (done <= 0f) return
    // One stroke for all that is played, so no seam shows where the wave leaves the straight line.
    val from = done - wave.width
    val path = Path().apply {
        moveTo(0f, y)
        lineTo(from, y)
        seekWaveShape(wave, roll.phase, roll.life).forEachIndexed { i, dy -> lineTo(from + wave.width * i / WavePoints, y + dy) }
    }
    drawPath(path, accent, style = Stroke(width = thick, join = StrokeJoin.Round))
}
