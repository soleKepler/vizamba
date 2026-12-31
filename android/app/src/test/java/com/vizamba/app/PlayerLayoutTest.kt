package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PlayerLayoutTest {
    @Test
    fun aTallPhoneHasASquareCoverAndRoomUnderIt() {
        assertEquals(PlayerRoom(411f, 83f, false), playerRoom(411f, 866f, 372f, 160f))
    }

    @Test
    fun aShortPhoneCropsTheCoverAndNothingElse() {
        assertEquals(PlayerRoom(268f, 0f, false), playerRoom(360f, 640f, 372f, 160f))
    }

    @Test
    fun withoutRoomTheSmallCardStandsInstead() {
        assertTrue(playerRoom(360f, 500f, 372f, 160f).small)
        // A player narrower than the least cover still shows its square.
        assertFalse(playerRoom(120f, 500f, 372f, 160f).small)
    }

    @Test
    fun nothingIsEverCut() {
        for (h in 300..1000 step 20) for (w in listOf(320f, 360f, 411f, 600f)) {
            val room = playerRoom(w, h.toFloat(), 372f, 160f)
            assertTrue("$w x $h", room.cover + room.under + 372f <= maxOf(h.toFloat(), 372f) + 0.01f && room.cover <= w)
        }
    }

    @Test
    fun linesUnderTheCoverNeedTheirRoom() {
        assertEquals(0, underLines(55f, 56f, 28f, 16f))
        assertEquals(1, underLines(56f, 56f, 28f, 16f))
        assertEquals(2, underLines(83f, 56f, 28f, 16f))
        // Large text: one line, however little it leaves round it.
        assertEquals(1, underLines(83f, 56f, 56f, 16f))
    }

    @Test
    fun aChoiceNobodyKnowsIsLyrics() {
        assertEquals(UnderCover.Lyrics, underCoverOf(null))
        assertEquals(UnderCover.Lyrics, underCoverOf("clock"))
        for (u in UnderCover.values()) assertEquals(u, underCoverOf(u.stored))
    }

    /** The header with the visualizer's drop-down: the words leave before anything is cut, and the drop-down gives way last. */
    @Test
    fun theHeadersWordsLeaveBeforeTheDropDownIsNarrower() {
        assertEquals(HeadRoom(words = true, pick = 0f), headRoom(411f, icons = 2, closes = true, party = false, picks = false))
        assertEquals("one icon", HeadRoom(words = true, pick = 136f), headRoom(411f, icons = 1, closes = true, party = false, picks = true))
        assertEquals("the devices too", HeadRoom(words = false, pick = 136f), headRoom(411f, icons = 2, closes = true, party = false, picks = true))
        assertEquals("small, in a party", 80f, headRoom(320f, icons = 2, closes = true, party = true, picks = true).pick, 0f)
    }

    @Test
    fun nothingInTheHeaderIsPushedOut() {
        for (w in 304..900 step 4) for (icons in 1..2) for (closes in listOf(true, false)) for (party in listOf(true, false)) {
            val room = headRoom(w.toFloat(), icons, closes, party, picks = true)
            val taken = 16f + icons * 56f + (if (closes) 56f else 0f) + room.pick + 8f + (if (party) 48f else 0f)
            assertTrue("$w $icons $closes $party: $taken", taken <= w)
            assertTrue("$w $icons $closes $party: ${room.pick}", room.pick >= 48f)
        }
    }

    @Test
    fun thePauseCountsDownToOne() {
        assertNull(pauseSeconds(-1))
        assertEquals(1, pauseSeconds(0))
        assertEquals(1, pauseSeconds(1000))
        assertEquals(3, pauseSeconds(2001))
    }
}
