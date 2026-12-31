package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Test

class MotionTest {
    @Test fun eitherSwitchStopsMovement() {
        assertEquals(220, motionMillis(220, ours = true, system = 1f))
        assertEquals(0, motionMillis(220, ours = false, system = 1f))
        assertEquals(0, motionMillis(220, ours = true, system = 0f))
    }

    @Test fun rowKeysStayWithTheirSongAndNeverRepeat() {
        assertEquals(listOf("a#1", "b#1", "a#2"), occurrenceKeys(listOf("a", "b", "a")))
        // Taking "b" out leaves the other rows their keys.
        assertEquals(listOf("a#1", "a#2"), occurrenceKeys(listOf("a", "a")))
    }

    @Test fun coversLeaveBeforeTheyWouldTouch() {
        assertEquals(0, coversIn(34f, 48f, 8f))
        assertEquals(1, coversIn(48f, 48f, 8f))
        assertEquals(3, coversIn(900f, 48f, 8f))
        assertEquals(0, coversIn(-20f, 48f, 8f))
    }

    @Test
    fun dealtCoversStayOneEntryACard() {
        val dealt = Dealt()
        assertEquals(null, dealt.of("dice", "1:0"))
        repeat(100) { dealt.put("dice", "1:$it", listOf("c$it")) }
        dealt.put("all", "1", listOf("a"))
        assertEquals(2, dealt.size)
        assertEquals(listOf("c99"), dealt.of("dice", "1:99"))
        // A new key has nothing yet, and shows the last covers meanwhile.
        assertEquals(null, dealt.of("dice", "2:99"))
        assertEquals(listOf("c99"), dealt.last("dice"))
        dealt.put("dice", "2:99", emptyList())
        assertEquals(listOf("c99"), dealt.last("dice"))
        assertEquals(null, dealt.of("dice", "2:99"))
    }
}
