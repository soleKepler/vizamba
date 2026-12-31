package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

private const val DAY = 86_400L
private const val NOW = 2_000 * DAY

class SupportTest {
    @Test
    fun nobodyIsAskedInTheirFirstWeek() {
        assertFalse(supportDue(true, NOW, 0, NOW))
        assertFalse(supportDue(true, NOW - 7 * DAY + 1, 0, NOW))
        assertTrue(supportDue(true, NOW - 7 * DAY, 0, NOW))
    }

    @Test
    fun afterBeingShownItWaitsThreeDays() {
        assertFalse(supportDue(true, NOW - 30 * DAY, NOW - 3 * DAY + 1, NOW))
        assertTrue(supportDue(true, NOW - 30 * DAY, NOW - 3 * DAY, NOW))
    }

    @Test
    fun switchedOffOrNotCountingYetItNeverComes() {
        assertFalse(supportDue(false, NOW - 30 * DAY, 0, NOW))
        assertFalse(supportDue(true, 0, 0, NOW))
    }

    @Test
    fun theFirstStartIsRememberedAndTimesAheadOfTheClockArePulledBack() {
        assertEquals(NOW to 0L, supportSettle(0, 0, NOW))
        assertEquals((NOW - DAY) to (NOW - DAY), supportSettle(NOW - DAY, NOW - DAY, NOW))
        assertEquals(NOW to NOW, supportSettle(NOW + DAY, NOW + 9 * DAY, NOW))
    }
}
