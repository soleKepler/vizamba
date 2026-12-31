package com.vizamba.app

import kotlin.math.exp
import kotlin.math.max
import kotlin.math.min

enum class VizKind(val index: Int, val label: String) {
    Bars(0, "Bars"), Wave(1, "Wave"), Circle(2, "Circle"), Mirror(3, "Mirror"), Dots(7, "Dots"),
    Terrain(8, "Terrain"), Particles(9, "Particles"), Horizon(10, "Horizon"), Pool(11, "Pool"), Layers(12, "Layers"), Vortex(13, "Vortex");

    companion object {
        /** The way at saved place `i` (the desktop's places); one this phone has not got is Bars. */
        fun of(i: Int): VizKind = entries.firstOrNull { it.index == i } ?: Bars
    }
}

/** The loudest of band group [i] of [count] (the groups share the bands evenly). */
fun pooled(bands: FloatArray, i: Int, count: Int): Float {
    val n = bands.size
    if (n == 0 || count == 0) return 0f
    val from = i * n / count
    val to = min(max((i + 1) * n / count, from + 1), n)
    var m = 0f
    for (k in min(from, n - 1) until to) m = max(m, bands[k])
    return m
}

/** One step [dt] long of the shown bands towards [target]: a quick rise, and a fall that speeds up with the height. */
fun smoothBands(shown: FloatArray, target: FloatArray, dt: Float): FloatArray {
    val next = if (shown.size == target.size) shown.copyOf() else FloatArray(target.size)
    val attack = 1f - exp(-dt / Se.Viz.Attack)
    for (i in target.indices) {
        val s = next[i]
        next[i] = if (target[i] > s) s + (target[i] - s) * attack else max(s - dt * (Se.Viz.FallBase + Se.Viz.FallGravity * s * s), target[i])
    }
    return next
}

/** Peak caps: each stays at the highest its band reached for [Se.Viz.CapHold] seconds, then falls with gravity, never below the band. */
class Caps {
    var level = FloatArray(0)
    private var hold = FloatArray(0)
    private var speed = FloatArray(0)

    fun step(bands: FloatArray, dt: Float) {
        if (level.size != bands.size) { level = FloatArray(bands.size); hold = FloatArray(bands.size); speed = FloatArray(bands.size) }
        for (i in bands.indices) {
            if (bands[i] >= level[i]) { level[i] = bands[i]; hold[i] = Se.Viz.CapHold; speed[i] = 0f }
            else if (hold[i] > 0f) hold[i] -= dt
            else { speed[i] += Se.Viz.CapGravity * dt; level[i] = max(level[i] - speed[i] * dt, bands[i]) }
        }
    }
}

/** How many bars fit [widthPx] when a slot is [slotPx]: fewer when narrow. */
fun barCount(widthPx: Float, slotPx: Float): Int = (widthPx / slotPx).toInt().coerceIn(Se.Viz.BarsMin, Se.Viz.BarsMax)

/** How many dot columns and rows fit a picture [w] by [h] when a dot's cell is [slot]. */
fun dotGrid(w: Float, h: Float, slot: Float): Pair<Int, Int> =
    (w / slot).toInt().coerceIn(Se.Viz.BarsMin, Se.Viz.DotsMax) to (h / slot).toInt().coerceIn(Se.Viz.DotRowsMin, Se.Viz.DotRowsMax)

/** How far the colour of bar [i] has drifted from the accent towards the accent turned (0 to 1): neighbours differ a little and the row drifts with [time]. */
fun barDrift(time: Float, i: Int): Float = 0.5f + 0.5f * kotlin.math.sin(time * Se.Viz.Flow + i * Se.Viz.FlowStep)
