package com.vizamba.app

import kotlin.math.abs
import kotlin.math.floor
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class SeekWaveTest {
    @Test fun theWaveGrowsOutOfTheStartOfTheLine() {
        assertEquals(SeekWaveSize(0f, 0f), seekWaveSize(0f, 32f, 3f))
        assertEquals(SeekWaveSize(16f, 1.5f), seekWaveSize(16f, 32f, 3f))
        assertEquals(SeekWaveSize(32f, 3f), seekWaveSize(300f, 32f, 3f))
    }

    private val full = SeekWaveSize(32f, 3f)

    @Test fun whenNothingPlaysItIsAStraightLine() {
        for (i in 0 until 20) assertTrue(seekWaveShape(full, i / 20f, 0f).all { it == 0f })
    }

    @Test fun theRollStaysWithinItsSwingAndEndsOnTheLine() {
        for (i in 0 until 100) for (life in listOf(0.3f, 1f)) {
            val ys = seekWaveShape(full, i / 100f, life)
            assertEquals(WavePoints + 1, ys.size)
            assertTrue(ys.all { abs(it) <= 3.001f * life })
            assertEquals(0f, ys.first(), 0.01f)
            assertEquals(0f, ys.last(), 0.01f)
            // It leaves the line and comes back to it without a corner.
            assertEquals(0f, ys[1], 0.02f)
            assertEquals(0f, ys[WavePoints - 1], 0.02f)
        }
    }

    /** One wave moving through, never a row of small bumps: at most a crest, a trough and the start of the next. */
    @Test fun theRollIsSmoothWithNoSmallBumps() {
        for (i in 0 until 200) {
            val slopes = seekWaveShape(full, i / 200f, 1f).asList().zipWithNext { a, b -> b - a }.filter { abs(it) > 0.001f }
            val turns = slopes.zipWithNext { a, b -> (a > 0f) != (b > 0f) }.count { it }
            assertTrue("$turns turns at $i", turns <= 3)
        }
    }

    @Test fun itRollsTowardsTheSongsPlaceAndComesRound() {
        fun crest(phase: Float) = seekWaveShape(full, phase, 1f).let { ys -> ys.indices.minBy { ys[it] } }
        assertTrue(crest(0.75f) > crest(0.65f) + 2)
        val a = seekWaveShape(full, 0f, 1f)
        val b = seekWaveShape(full, 1f, 1f)
        for (i in a.indices) assertEquals(a[i], b[i], 0.01f)
    }

    @Test fun itRollsOnlyWhileTheSongPlaysAndFlattensWhenItStops() {
        assertEquals(SeekRoll(), seekWaveStep(SeekRoll(), false, 0.1f))
        val on = seekWaveStep(SeekRoll(), true, 0.1f)
        assertTrue(on.life > 0f && on.life < 1f && on.phase > 0f)
        var roll = SeekRoll(0.2f, 1f)
        repeat(30) { roll = seekWaveStep(roll, false, 0.033f) }
        assertEquals(SeekRoll(), roll)
    }

    private val frame = 1f / 120f

    /** A song of 200 s, its place read three times a second, drawn 120 times a second. */
    @Test fun betweenReadingsTheLineMovesEvenly() {
        val rate = 1f / 200f
        var shown = 0.2f
        val steps = (0 until 120 * 6).map {
            val read = 0.2f + rate * floor(it * frame * 1000f / 300f) * 0.3f
            val next = seekGlide(shown, read, rate, frame)
            val step = (next - shown) / (rate * frame)
            shown = next
            step
        }.drop(120 * 3)
        assertTrue("steps between ${steps.min()} and ${steps.max()}", steps.min() > 0.85f && steps.max() < 1.15f)
    }

    @Test fun aSeekJumpsAndAStillLineIsWhereTheSongIs() {
        assertEquals(0.5f, seekGlide(0.1f, 0.5f, 0.005f, frame), 0f)
        assertEquals(0.1f, seekGlide(0.5f, 0.1f, 0.005f, frame), 0f)
        assertEquals(0.301f, seekGlide(0.3f, 0.301f, 0f, frame), 0f)
    }

    /** A song still loading does not move; the line waits a little way past it and never steps back. */
    @Test fun aStalledSongDoesNotRunAwayOrStepBack() {
        var shown = 0.4f
        repeat(120 * 5) {
            val next = seekGlide(shown, 0.4f, 0.005f, frame)
            assertTrue("$next", next >= shown && next <= 0.4f + 0.005f * 1.3f)
            shown = next
        }
    }
}
