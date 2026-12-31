package com.vizamba.app

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PointMode
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin
import kotlin.math.sqrt

class VizHistory {
    private val cells = FloatArray(Se.Viz.Columns * Se.Viz.Pitches)
    var head = 0
        private set
    var since = 0f
        private set

    fun step(bands: FloatArray, dt: Float) {
        since += dt
        val every = 1f / Se.Viz.ColumnsPerSecond
        while (since >= every) {
            since -= every
            head = (head + 1) % Se.Viz.Columns
            for (row in 0 until Se.Viz.Pitches) cells[head * Se.Viz.Pitches + row] = pooled(bands, row, Se.Viz.Pitches)
        }
    }

    fun silent(): Boolean = cells.all { it <= 0f }

    /** The loudness [age] columns ago (0 the newest) and at pitch [pitch], both between the cells around them. */
    fun sample(age: Float, pitch: Float): Float {
        val a = age.coerceIn(0f, (Se.Viz.Columns - 1).toFloat())
        val b = pitch.coerceIn(0f, (Se.Viz.Pitches - 1).toFloat())
        val a0 = floor(a).toInt()
        val b0 = floor(b).toInt()
        val a1 = min(a0 + 1, Se.Viz.Columns - 1)
        val b1 = min(b0 + 1, Se.Viz.Pitches - 1)
        fun at(col: Int, row: Int) = cells[((head + Se.Viz.Columns - col) % Se.Viz.Columns) * Se.Viz.Pitches + row]
        val near = at(a0, b0) + (at(a0, b1) - at(a0, b0)) * (b - b0)
        val far = at(a1, b0) + (at(a1, b1) - at(a1, b0)) * (b - b0)
        return near + (far - near) * (a - a0)
    }

    /** The age at a place [t] (0 to 1) along the way the sound travels: it glides, so a new column moves nothing by a step. */
    fun ageAt(t: Float): Float = t * (Se.Viz.Columns - 1) - (since * Se.Viz.ColumnsPerSecond).coerceIn(0f, 1f)
}

/** Rows of points, far to near (or inner to outer), and how strongly the whole sheet shows. */
class Sheet(val rows: List<List<Offset>>, val strength: Float)

/** How many points across and rows deep a sheet gets, [slot] being the room of one point. */
fun meshSize(w: Float, h: Float, slot: Float): Pair<Int, Int> =
    (w / slot).toInt().coerceIn(Se.Viz.AcrossMin, Se.Viz.AcrossMax) to (h / slot).toInt().coerceIn(Se.Viz.DeepMin, Se.Viz.DeepMax)

private fun terrain(d: VizHistory, w: Float, h: Float, slot: Float, horizon: Float, eye: Float): Sheet {
    val (across, deep) = meshSize(w, h, slot)
    val rows = (0 until deep).map { i ->
        val near = i / (deep - 1f)
        val z = Se.Viz.ZFar + (Se.Viz.ZNear - Se.Viz.ZFar) * near
        val age = d.ageAt(near)
        (0 until across).map { j ->
            val u = j / (across - 1f) * 2f - 1f
            val height = d.sample(age, abs(u) * (Se.Viz.Pitches - 1)) * Se.Viz.Hill
            Offset(w / 2f + u * Se.Viz.GroundHalf / z * w / 2f, horizon + (eye - height) / z * h * Se.Viz.Focal)
        }
    }
    return Sheet(rows, 1f)
}

/** Rings of the last seconds travelling out from the middle; [vortex] winds them and lets the middle sink. */
private fun rings(d: VizHistory, w: Float, h: Float, slot: Float, time: Float, vortex: Boolean): Sheet {
    val count = (min(w, h) / slot).toInt().coerceIn(Se.Viz.RingsMin, Se.Viz.RingsMax)
    val scale = min(w * Se.Viz.DiscW, h * Se.Viz.DiscH)
    val rows = (0 until count).map { i ->
        val r = (i + 1f) / count
        val age = d.ageAt(r)
        (0..Se.Viz.Round).map { j ->
            val turn = j / Se.Viz.Round.toFloat()
            val loud = d.sample(age, abs(turn * 2f - 1f) * (Se.Viz.Pitches - 1))
            var angle = turn * 2f * Math.PI.toFloat()
            var up = loud * Se.Viz.WaveLift
            if (vortex) {
                angle += (1f - r) * Se.Viz.Twist + time * Se.Viz.VortexSpin
                up -= (1f - r) * (1f - r) * Se.Viz.Funnel
            }
            val tilt = if (vortex) Se.Viz.VortexTilt else Se.Viz.PoolTilt
            val near = 1f / (1f - sin(angle) * r * Se.Viz.Perspective)
            Offset(w / 2f + cos(angle) * r * scale * near, h / 2f + (sin(angle) * r * tilt - up) * scale * near)
        }
    }
    return Sheet(rows, 1f)
}

private fun layers(d: VizHistory, w: Float, h: Float, slot: Float): List<Sheet> {
    val (across, _) = meshSize(w, h, slot)
    fun disc(off: Float, strength: Float): Sheet {
        val rows = (0 until Se.Viz.LayerLines).map { i ->
            val z = i / (Se.Viz.LayerLines - 1f) * 2f - 1f
            val wide = sqrt(1f - z * z * Se.Viz.LayerRound)
            val age = d.ageAt((z + 1f) * 0.25f)
            (0 until across).map { j ->
                val x = j / (across - 1f) * 2f - 1f
                val jag = Se.Viz.JagFloor + (1f - Se.Viz.JagFloor) * sin(j * Se.Viz.JagAlong + i * Se.Viz.JagAcross)
                val loud = d.sample(age, abs(x) * (Se.Viz.Pitches - 1))
                Offset(w / 2f + x * wide * w * Se.Viz.LayerHalf, h / 2f + off * h + z * h * Se.Viz.LayerThick - loud * jag * wide * h * Se.Viz.LayerLift)
            }
        }
        return Sheet(rows, strength)
    }
    return listOf(disc(-Se.Viz.LayerApart, Se.Viz.LayerBehind), disc(Se.Viz.LayerApart, Se.Viz.LayerBehind), disc(0f, 1f))
}

/** The sheets of a way that draws in space; none for the flat ways. */
fun sheets(kind: VizKind, d: VizHistory, w: Float, h: Float, slot: Float, time: Float): List<Sheet> = when (kind) {
    VizKind.Terrain, VizKind.Particles -> listOf(terrain(d, w, h, slot, h * Se.Viz.Horizon, Se.Viz.Eye))
    VizKind.Horizon -> {
        val floor = terrain(d, w, h, slot, h * Se.Viz.HorizonMid, Se.Viz.EyeLow)
        listOf(Sheet(floor.rows.map { row -> row.map { Offset(it.x, h - it.y) } }, floor.strength), floor)
    }
    VizKind.Pool -> listOf(rings(d, w, h, slot, time, vortex = false))
    VizKind.Vortex -> listOf(rings(d, w, h, slot, time, vortex = true))
    VizKind.Layers -> layers(d, w, h, slot)
    else -> emptyList()
}

/** The colour and alpha of the [i]th of [n] rows: drifting like the bars, stronger the nearer. */
private fun rowColour(i: Int, n: Int, strength: Float, time: Float, second: Color): Pair<Color, Float> {
    val near = i / (max(n, 2) - 1f)
    return lerp(Se.Accent, second, barDrift(time, i)).copy(alpha = (Se.Viz.MeshFar + (Se.Viz.MeshNear - Se.Viz.MeshFar) * near) * strength) to near
}

/** Sheets as wire: every row a line, joined to the next by struts and diagonals. */
fun DrawScope.wires(sheets: List<Sheet>, time: Float, second: Color) {
    for (sheet in sheets) {
        val n = sheet.rows.size
        sheet.rows.forEachIndexed { i, row ->
            val next = sheet.rows.getOrNull(i + 1)
            val path = Path()
            path.moveTo(row[0].x, row[0].y)
            for (k in 1 until row.size) path.lineTo(row[k].x, row[k].y)
            if (next != null) {
                for (j in row.indices) {
                    path.moveTo(row[j].x, row[j].y)
                    path.lineTo(next[j].x, next[j].y)
                    if (j + 1 < row.size) path.lineTo(row[j + 1].x, row[j + 1].y)
                }
            }
            val (colour, near) = rowColour(i, n, sheet.strength, time, second)
            drawPath(path, colour, style = Stroke(width = (1f + near * Se.Viz.MeshThicken).dp.toPx()))
        }
    }
}

/** Sheets as points, bigger the nearer; with [arms], lines wind from ring to ring as well. */
fun DrawScope.specks(sheets: List<Sheet>, time: Float, second: Color, arms: Boolean) {
    for (sheet in sheets) {
        val n = sheet.rows.size
        sheet.rows.forEachIndexed { i, row ->
            val (colour, near) = rowColour(i, n, sheet.strength, time, second)
            val radius = (Se.Viz.SpeckMin + (Se.Viz.SpeckMax - Se.Viz.SpeckMin) * near * near).dp.toPx()
            drawPoints(row, PointMode.Points, colour, strokeWidth = 2f * radius, cap = StrokeCap.Round)
            val next = sheet.rows.getOrNull(i + 1)
            if (arms && next != null) {
                for (j in row.indices step Se.Viz.ArmEvery) drawLine(colour.copy(alpha = colour.alpha * Se.Viz.ArmAlpha), row[j], next[j], Se.Size.Hairline.toPx())
            }
        }
    }
}
