package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Test

class SleepTimerTest {
    @Test fun aStartedMinuteCountsWhole() {
        assertEquals(15L, minutesLeft(900_000L, 0L))
        assertEquals(15L, minutesLeft(900_000L, 1L))
        assertEquals(14L, minutesLeft(900_000L, 60_000L))
        assertEquals(1L, minutesLeft(900_000L, 899_000L))
        // Never "0 min" while it still runs.
        assertEquals(1L, minutesLeft(900_000L, 901_000L))
    }
}
