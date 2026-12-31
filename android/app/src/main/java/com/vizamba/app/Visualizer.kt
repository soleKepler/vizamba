package com.vizamba.app

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.indication
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.border
import androidx.compose.ui.Alignment
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay

@Composable
fun VisualizerView() {
    val context = LocalContext.current
    var tick by remember { mutableLongStateOf(0L) }
    var shown by remember { mutableStateOf(FloatArray(0)) }
    var time by remember { mutableFloatStateOf(0f) }
    val kind = VizKind.of(Settings.visualizerKind.value)
    val caps = remember { Caps() }
    val history = remember { VizHistory() }
    LaunchedEffect(kind) {
        var last = 0L
        // The last samples seen; the first read is what was already there, which is not sound yet.
        var heard: FloatArray? = null
        var still = 0f
        while (true) {
            val t = withFrameNanos { it }
            val dt = if (last == 0L) 0.016f else (t - last) / 1e9f
            last = t
            var target = Native.visualizer(if (kind == VizKind.Wave) 1 else 0)
            if (kind != VizKind.Wave) {
                // Paused, the engine keeps handing over its last samples: what stays the same for a while is silence, and the
                // picture dies down to nothing.
                if (heard == null) { heard = target; still = Se.Viz.StillAfter * 2f } else if (target.contentEquals(heard)) still += dt else { heard = target; still = 0f }
                if (still > Se.Viz.StillAfter || target.isEmpty()) target = FloatArray(maxOf(shown.size, target.size))
            }
            if (kind != VizKind.Wave) {
                val next = smoothBands(shown, target, dt)
                caps.step(next, dt)
                history.step(next, dt)
                if (next.all { it <= 0f } && caps.level.all { it <= 0f } && history.silent()) {
                    // Nothing to show lies still: draw it once, then only look now and then whether there is sound again.
                    if (shown.any { it > 0f } || tick == 0L) { shown = next; tick = t }
                    delay(Se.Viz.IdlePollMs)
                    last = 0L
                    continue
                }
                if (Settings.animations.value) time = (time + dt) % Se.Viz.Wrap
                shown = next
            } else {
                shown = target
            }
            tick = t
        }
    }
    // The ways in space reach past their ground: nothing of them may lie over the song's line or its times.
    Canvas(Modifier.fillMaxSize().ownSheet().clipToBounds()) {
        tick.let { }
        val values = shown
        if (values.isEmpty()) return@Canvas
        val second = secondColour(Se.Accent)
        fun space() = sheets(kind, history, size.width, size.height, Se.Viz.MeshSlot.toPx(), time)
        when (kind) {
            VizKind.Bars -> bars(values, caps.level, mirrored = false, time = time)
            VizKind.Mirror -> bars(values, caps.level, mirrored = true, time = time)
            VizKind.Wave -> wave(values, time, second)
            VizKind.Circle -> circle(values, time, second)
            VizKind.Dots -> dots(values, caps.level, time, second)
            VizKind.Terrain, VizKind.Horizon, VizKind.Layers -> wires(space(), time, second)
            VizKind.Particles, VizKind.Pool -> specks(space(), time, second, arms = false)
            VizKind.Vortex -> specks(space(), time, second, arms = true)
        }
    }
}

@Composable
fun VisualizerPick(width: Dp, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val kind = VizKind.of(Settings.visualizerKind.value)
    var open by remember { mutableStateOf(false) }
    Box(modifier) {
        // The box is drawn 40 dp high; what takes the finger is a full target.
        val source = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
        val face = buttonLook(primary = false, on = false, enabled = true)
        Box(Modifier.heightIn(min = Se.Target).clickable(source, indication = null, onClickLabel = tr("Change how the sound is drawn")) { open = true }, contentAlignment = Alignment.Center) {
            Row(
                Modifier.gives(source).heightIn(min = Se.Target - Se.xs).width(width).buttonFace(face.fill, face.edge).indication(source, androidx.compose.foundation.LocalIndication.current).padding(horizontal = if (width < Se.Viz.PickW) Se.xs else Se.m),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(tr(kind.label), style = Se.Body.copy(color = Se.Primary), maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                Icon(Ph.CARET_DOWN, Se.Secondary, Se.Size.IconS)
            }
        }
        SeMenu(open, { open = false }) {
            VizKind.entries.forEach { k ->
                androidx.compose.material3.DropdownMenuItem(text = { Text(tr(k.label), style = Se.Body.copy(color = if (k == kind) Se.Accent else Se.Primary)) }, onClick = { open = false; Settings.setVisualizerKind(context, k.index) })
            }
        }
    }
}

private fun androidx.compose.ui.graphics.drawscope.DrawScope.capColour(): Color = lerp(Se.Accent, Se.Primary, Se.Viz.CapMix)

private fun androidx.compose.ui.graphics.drawscope.DrawScope.bars(values: FloatArray, caps: FloatArray, mirrored: Boolean, time: Float = 0f) {
    val n = barCount(size.width, Se.Viz.BarSlot.toPx())
    val gap = Se.Size.VisualizerGap.toPx()
    val barWidth = ((size.width - gap * (n - 1)) / n).coerceAtLeast(1f)
    val rail = Se.Size.VisualizerMin.toPx()
    val room = (if (mirrored) size.height / 2f else size.height) - rail
    val radius = minOf(Themes.now.soft.toPx(), barWidth / 2f)
    val second = secondColour(Se.Accent)
    for (i in 0 until n) {
        val v = pooled(values, i, n)
        val x = i * (barWidth + gap)
        val reach = (v * room).coerceAtLeast(rail)
        val corner = CornerRadius(minOf(radius, reach / (if (mirrored) 1f else 2f)))
        val colour = Se.Accent.copy(alpha = if (v > 0f) 1f else 0.35f)
        val peak = pooled(caps, i, n) * room
        if (mirrored) {
            if (v > 0f) {
                // The bars' gradient, strongest at the middle line.
                val tone = lerp(Se.Accent, second, barDrift(time, i))
                val brush = androidx.compose.ui.graphics.Brush.verticalGradient(
                    listOf(tone.copy(alpha = Se.Viz.BarTip), tone.copy(alpha = Se.Viz.BarFoot), tone.copy(alpha = Se.Viz.BarTip)),
                    startY = size.height / 2f - reach, endY = size.height / 2f + reach,
                )
                drawRoundRect(brush, Offset(x, size.height / 2f - reach), Size(barWidth, 2f * reach), corner)
            } else drawRoundRect(colour, Offset(x, size.height / 2f - reach), Size(barWidth, 2f * reach), corner)
            if (peak > reach + 2f * rail) {
                drawRect(capColour(), Offset(x, size.height / 2f - peak - rail), Size(barWidth, rail))
                drawRect(capColour(), Offset(x, size.height / 2f + peak), Size(barWidth, rail))
            }
        } else {
            if (v > 0f) {
                // A gradient up the bar, in a colour that drifts between the accent and the accent turned (the old Gradient way's look).
                val tone = lerp(Se.Accent, second, barDrift(time, i))
                val brush = androidx.compose.ui.graphics.Brush.verticalGradient(listOf(tone.copy(alpha = Se.Viz.BarTip), tone.copy(alpha = Se.Viz.BarFoot)), startY = size.height - reach, endY = size.height)
                drawRoundRect(brush, Offset(x, size.height - reach), Size(barWidth, reach), corner)
            } else drawRoundRect(colour, Offset(x, size.height - reach), Size(barWidth, reach), corner)
            if (peak > reach + 2f * rail) drawRect(capColour(), Offset(x, size.height - peak - rail), Size(barWidth, rail))
        }
    }
}

/** A gradient from one point to another through the drifting colours, [strength] strong: for one shape that spans the picture. */
private fun across(from: Offset, to: Offset, time: Float, strength: Float, second: Color) = androidx.compose.ui.graphics.Brush.linearGradient(
    List(4) { lerp(Se.Accent, second, barDrift(time, it * 4)).copy(alpha = strength) }, start = from, end = to,
)

/** The wave as a ribbon: the line, the area between it and the middle in a faint fill, and its mirror image fainter still. */
private fun androidx.compose.ui.graphics.drawscope.DrawScope.wave(values: FloatArray, time: Float, second: Color) {
    val n = values.size
    if (n < 3) return
    val w = size.width
    val h = size.height
    fun curve(sign: Float, close: Boolean): Path {
        val path = Path()
        fun at(i: Int) = Offset(w * i / (n - 1), h / 2f - sign * values[i] * h / 2f)
        if (close) { path.moveTo(0f, h / 2f); path.lineTo(at(0).x, at(0).y) } else path.moveTo(at(0).x, at(0).y)
        for (i in 1 until n - 1) {
            val p = at(i)
            val q = at(i + 1)
            path.quadraticTo(p.x, p.y, (p.x + q.x) / 2f, (p.y + q.y) / 2f)
        }
        path.lineTo(at(n - 1).x, at(n - 1).y)
        if (close) { path.lineTo(w, h / 2f); path.close() }
        return path
    }
    drawLine(Se.Track, Offset(0f, h / 2f), Offset(w, h / 2f), Se.Size.Hairline.toPx())
    drawPath(curve(1f, true), across(Offset.Zero, Offset(w, 0f), time, Se.Viz.WaveFill, second))
    drawPath(curve(-1f, false), across(Offset.Zero, Offset(w, 0f), time, Se.Viz.WaveEcho, second), style = Stroke(width = Se.Size.VisualizerLine.toPx(), cap = StrokeCap.Round))
    drawPath(curve(1f, false), across(Offset.Zero, Offset(w, 0f), time, 1f, second), style = Stroke(width = Se.Size.VisualizerLine.toPx(), cap = StrokeCap.Round))
}

/** Bars round a circle: the bands run round once, mirrored, so the two halves match; the ring turns slowly by itself. */
private fun androidx.compose.ui.graphics.drawscope.DrawScope.circle(values: FloatArray, time: Float, second: Color) {
    val c = Offset(size.width / 2f, size.height / 2f)
    val radius = minOf(size.width, size.height) / 2f
    val hole = radius * Se.Viz.Hole
    val half = Se.Viz.Spokes / 2
    val spokeW = (2f * Math.PI.toFloat() * hole / Se.Viz.Spokes * 0.55f).coerceAtLeast(Se.Size.VisualizerMin.toPx())
    val spin = time * 0.12f
    drawCircle(Se.Track, hole, c, style = Stroke(width = Se.Size.Hairline.toPx()))
    val brush = across(Offset(c.x - radius, c.y - radius), Offset(c.x + radius, c.y + radius), time, Se.Viz.BarFoot, second)
    for (k in 0 until Se.Viz.Spokes) {
        val band = if (k < half) k else Se.Viz.Spokes - 1 - k
        val v = pooled(values, band, half)
        val angle = 2f * Math.PI.toFloat() * k / Se.Viz.Spokes - Math.PI.toFloat() / 2f + spin
        val reach = hole + (radius - hole - spokeW) * v.coerceAtLeast(Se.Size.VisualizerMin.toPx() / radius)
        val dx = kotlin.math.cos(angle)
        val dy = kotlin.math.sin(angle)
        drawLine(brush, Offset(c.x + dx * (hole + spokeW / 2f), c.y + dy * (hole + spokeW / 2f)), Offset(c.x + dx * reach, c.y + dy * reach), spokeW, StrokeCap.Round)
    }
}

/** A dot matrix: every column lights as many dots as its band is loud, with one brighter dot for its peak. */
private fun androidx.compose.ui.graphics.drawscope.DrawScope.dots(values: FloatArray, caps: FloatArray, time: Float, second: Color) {
    val (cols, rows) = dotGrid(size.width, size.height, Se.Viz.DotSlot.toPx())
    val cw = size.width / cols
    val ch = size.height / rows
    val radius = ((minOf(cw, ch) - Se.xxs.toPx()) / 2f).coerceAtLeast(1f)
    for (c in 0 until cols) {
        val on = Math.round(pooled(values, c, cols) * rows)
        val peak = Math.round(pooled(caps, c, cols) * rows)
        val tone = lerp(Se.Accent, second, barDrift(time, c))
        for (r in 0 until rows) {
            val centre = Offset((c + 0.5f) * cw, size.height - (r + 0.5f) * ch)
            when {
                // Up each column as up a bar.
                r < on -> drawCircle(tone.copy(alpha = 1f - (1f - Se.Viz.BarTip) * r / (rows - 1f)), radius, centre)
                r == peak - 1 && peak > on -> drawCircle(capColour(), radius, centre)
                else -> drawCircle(Se.Track.copy(alpha = Se.Viz.DotOff), radius, centre)
            }
        }
    }
}
