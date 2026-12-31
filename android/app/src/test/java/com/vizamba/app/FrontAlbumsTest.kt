package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class FrontAlbumsTest {
    private val gap = 12f
    private fun left(ahead: Float) = ahead * (140f + gap) + frontPlace(ahead, 220f, 140f).from

    @Test fun theFrontOneIsLargeAndTheOthersAreSmall() {
        assertEquals(FrontPlace(0f, 220f, 1f), frontPlace(0f, 220f, 140f))
        for (ahead in listOf(1f, 2f, 7f)) assertEquals(FrontPlace(80f, 140f, 0f), frontPlace(ahead, 220f, 140f))
        assertEquals(FrontPlace(0f, 140f, 0f), frontPlace(-1f, 220f, 140f))
    }

    @Test fun theGapBetweenAlbumsIsTheSameWhileTheRowMoves() {
        for (step in -30..30) {
            val ahead = step / 10f
            val here = frontPlace(ahead, 220f, 140f)
            assertEquals("at $ahead", left(ahead + 1f), left(ahead) + here.side + gap, 0.01f)
            assertTrue(here.side in 140f..220f)
        }
    }
}
