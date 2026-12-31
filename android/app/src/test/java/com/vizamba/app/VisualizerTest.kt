package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The visualizer's shared shapes; the desktop's `viz.rs` and `visualizer.rs` ask the same. */
class VisualizerTest {
    @Test fun theWaysKeepTheDesktopsPlacesAndAnUnknownOneIsBars() {
        assertEquals(listOf(0, 1, 2, 3, 7, 8, 9, 10, 11, 12, 13), VizKind.entries.map { it.index })
        for (k in VizKind.entries) assertEquals(k, VizKind.of(k.index))
        assertEquals(VizKind.Bars, VizKind.of(99))
        assertEquals(VizKind.Bars, VizKind.of(5))
        assertEquals(VizKind.entries.size, VizKind.entries.map { it.label }.toSet().size)
    }

    @Test fun barsRiseFastAndFallSlowlyAndAHighBarFallsFaster() {
        var shown = smoothBands(FloatArray(3), floatArrayOf(1f, 0f, 0.5f), 0.016f)
        assertTrue(shown[0] > 0.5f && shown[1] == 0f)
        val before = shown[0]
        shown = smoothBands(shown, FloatArray(3), 0.016f)
        assertTrue(shown[0] < before && shown[0] > before - 0.1f)
        val high = smoothBands(floatArrayOf(0.9f), floatArrayOf(0f), 0.016f)[0]
        val low = smoothBands(floatArrayOf(0.2f), floatArrayOf(0f), 0.016f)[0]
        assertTrue(0.9f - high > 2f * (0.2f - low))
    }

    @Test fun capsHoldThenFallWithGravityAndNeverSinkIntoTheBar() {
        val caps = Caps()
        caps.step(floatArrayOf(0.8f, 0.2f), 0.025f)
        assertEquals(0.8f, caps.level[0], 0f)
        repeat(8) { caps.step(floatArrayOf(0.1f, 0.1f), 0.025f) }
        assertEquals(0.8f, caps.level[0], 0f)
        var last = 0.8f
        val drops = ArrayList<Float>()
        repeat(60) { caps.step(floatArrayOf(0.1f, 0.1f), 0.025f); drops += last - caps.level[0]; last = caps.level[0]; assertTrue(caps.level[0] >= 0.1f - 1e-6f) }
        assertTrue(drops[20] > drops[2])
        assertEquals(0.1f, caps.level[0], 1e-6f)
    }

    @Test fun pooledTakesTheLoudestOfItsShareAndTheGridsStayInTheirLimits() {
        val bands = FloatArray(40) { it / 40f }
        assertEquals(bands[39], pooled(bands, 5, 6), 0f)
        assertEquals(0f, pooled(FloatArray(0), 0, 4), 0f)
        assertEquals(Se.Viz.BarsMin, barCount(0f, 24f))
        assertEquals(Se.Viz.BarsMax, barCount(9000f, 24f))
        for ((w, h) in listOf(100f to 70f, 328f to 200f, 5000f to 5000f)) {
            val (c, r) = dotGrid(w, h, 12f)
            assertTrue(c in Se.Viz.BarsMin..Se.Viz.DotsMax && r in Se.Viz.DotRowsMin..Se.Viz.DotRowsMax)
        }
    }

    @Test fun theBarColoursDriftBetweenTheAccentAndTheTurnedAccentAndDifferByBar() {
        for (i in 0 until 40) for (t in listOf(0f, 1f, 50f)) assertTrue(barDrift(t, i) in 0f..1f)
        assertTrue(barDrift(0f, 0) != barDrift(0f, 3))
        assertTrue(barDrift(0f, 2) != barDrift(1f, 2))
        assertTrue(Se.Viz.BarFoot > Se.Viz.BarTip && Se.Viz.BarTip > 0f)
    }

    @Test fun everyWayInSpaceHasFinitePointsAndSoundRaisesTheGround() {
        val quiet = VizHistory()
        val loud = VizHistory()
        repeat(200) { loud.step(FloatArray(40) { 0.9f }, 0.025f) }
        assertTrue(quiet.silent() && !loud.silent())
        for (kind in listOf(VizKind.Terrain, VizKind.Particles, VizKind.Horizon, VizKind.Pool, VizKind.Layers, VizKind.Vortex)) {
            for ((w, h) in listOf(96f to 64f, 1000f to 700f)) {
                val all = sheets(kind, loud, w, h, 36f, 3f)
                assertTrue(kind.name, all.isNotEmpty() && all.all { s -> s.rows.all { r -> r.all { it.x.isFinite() && it.y.isFinite() } } })
            }
        }
        assertTrue(sheets(VizKind.Bars, loud, 300f, 200f, 36f, 0f).isEmpty())
        val flat = sheets(VizKind.Terrain, quiet, 1000f, 500f, 36f, 0f)[0].rows.last()
        val hills = sheets(VizKind.Terrain, loud, 1000f, 500f, 36f, 0f)[0].rows.last()
        assertTrue(hills[hills.size / 2].y < flat[0].y - 10f)
    }
}
