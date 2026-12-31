package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Test

class AccessibilityTest {
    @Test fun theSeekLineIsReadAsPositionOfLength() {
        assertEquals("1:23 of 3:45", seekWords(83_000, 225_000))
        assertEquals("0:00 of 0:00", seekWords(-5, 0))
    }

    @Test fun aStepMovesFiveSecondsAndStaysInTheSong() {
        // 5 s of a 200 s song is 2.5 %.
        assertEquals(0.525f, seekStep(0.5f, 200_000, forward = true), 1e-6f)
        assertEquals(0.475f, seekStep(0.5f, 200_000, forward = false), 1e-6f)
        assertEquals(0f, seekStep(0.01f, 200_000, forward = false), 0f)
        assertEquals(1f, seekStep(0.99f, 200_000, forward = true), 0f)
        assertEquals(0f, seekStep(0.5f, 0, forward = true), 0f)
    }

    @Test fun aBandsGainIsSaidWithItsSign() {
        assertEquals("+3 dB", gainWords(3f))
        assertEquals("0 dB", gainWords(0f))
        assertEquals("-2.5 dB", gainWords(-2.5f))
        assertEquals("+0.5 dB", gainWords(0.5f))
    }

    @Test fun aBandStepsByHalfADecibelWithinTheRange() {
        assertEquals(0.5f, gainStep(0f, up = true, max = 12f), 0f)
        assertEquals(-0.5f, gainStep(0f, up = false, max = 12f), 0f)
        assertEquals(12f, gainStep(12f, up = true, max = 12f), 0f)
        assertEquals(-12f, gainStep(-12f, up = false, max = 12f), 0f)
    }
}
