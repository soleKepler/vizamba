package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class KeptDrawingTest {
    @Test fun `what moves for looks lands on the same frames`() {
        assertEquals(66L, untilBeat(0, 66))
        assertEquals(1L, untilBeat(65, 66))
        // The slower beats are whole numbers of the quickest, so a slow one never asks for a frame of its own.
        assertEquals(0L, Se.Motion.Beat % Se.Motion.QuickBeat)
        assertEquals(0L, Se.Plate.FrameMillis % Se.Motion.QuickBeat)
        assertEquals(Se.Motion.Beat, Se.FlowField.FrameMillis)
    }

    @Test fun `a small picture covers the whole place and never vanishes`() {
        assertEquals(180, shrunk(720f, 4))
        assertEquals(181, shrunk(721f, 4))
        assertEquals(1, shrunk(0.5f, 4))
    }

    @Test fun `the grain shows on dark and light ground and stays faint`() {
        for (ground in listOf(0.15f, 0.44f, 0.9f)) for (g in listOf(-1f, -0.5f, 0.5f, 1f)) {
            val a = grainAlpha(g, ground)
            // What it does to the ground: towards white above nought, towards black under it.
            val change = if (g > 0) a * (1f - ground) else -a * ground
            assertTrue("$ground $g $change", kotlin.math.abs(change) in 0.005f..0.09f && (change > 0) == (g > 0))
        }
        assertEquals(0f, grainAlpha(0f, 0.5f), 0f)
    }

    /** While a list moves nothing drifts, and after it everything goes on from where it stood. */
    @Test
    fun whatDriftsStandsStillWhileAListMoves() {
        val held = Held()
        assertEquals(100L, held.at(100L, false))
        assertEquals(null, held.at(166L, true))
        assertEquals(null, held.at(900L, true))
        assertEquals(166L, held.at(966L, false))
        assertEquals(232L, held.at(1032L, false))
    }
}
