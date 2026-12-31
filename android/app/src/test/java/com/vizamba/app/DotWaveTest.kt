package com.vizamba.app

import org.junit.Assert.assertTrue
import org.junit.Test

class DotWaveTest {
    private val points = (0..20).flatMap { i -> (0..20).map { j -> i / 20f to j / 20f } }

    @Test fun theWaveIsOffTheTileWhereTheLoopStartsAndEnds() {
        for ((u, v) in points) assertTrue("($u, $v)", dotWave(u, v, 0f) < 0.05f && dotWave(u, v, 1f) < 0.05f)
    }

    @Test fun theWaveRunsFromTheTopLeftToTheBottomRight() {
        assertTrue(dotWave(0.25f, 0.25f, 0.37f) > 0.8f && dotWave(0.75f, 0.75f, 0.37f) < 0.2f)
        assertTrue(dotWave(0.75f, 0.75f, 0.63f) > 0.8f && dotWave(0.25f, 0.25f, 0.63f) < 0.2f)
    }
}
