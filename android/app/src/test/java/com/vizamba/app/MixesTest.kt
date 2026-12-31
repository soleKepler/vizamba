package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class MixesTest {
    @Test
    fun aMixIsKnownByItsComment() {
        assertTrue(isMix("vizamba:mix:today"))
        assertTrue(isMix("vizamba:mix:blend:bob"))
        assertTrue("made before the rename", isMix("soundera:mix:today") && isTodayMix("soundera:mix:today"))
        assertFalse(isMix(null))
        assertFalse(isMix("Songs for the road"))
    }

    @Test
    fun theQuestionComesOnceAndOnlyWhenSharingCanBeSwitchedOn() {
        assertTrue(mustAskMixes(share = false, asked = false, shown = false))
        // Not answered by the service yet, or no service that can make mixes.
        assertFalse(mustAskMixes(share = null, asked = false, shown = false))
        assertFalse(mustAskMixes(share = true, asked = false, shown = false))
        assertFalse(mustAskMixes(share = false, asked = true, shown = false))
        // Swiped away: quiet until the next start.
        assertFalse(mustAskMixes(share = false, asked = false, shown = true))
    }

    @Test
    fun theSwitchSaysWhyItCannotBeUsed() {
        assertEquals("Needs a server and the Activity service.", mixesWhy(usable = false, reason = "old", share = false, error = ""))
        assertEquals("The Activity service is too old for mixes.", mixesWhy(usable = true, reason = "old", share = null, error = ""))
        assertEquals("Mixes need a Navidrome server.", mixesWhy(usable = true, reason = "server", share = null, error = ""))
        assertEquals("Checking the activity service…", mixesWhy(usable = true, reason = "", share = null, error = ""))
        assertEquals("{0}", mixesWhy(usable = true, reason = "", share = null, error = "refused"))
        assertNull(mixesWhy(usable = true, reason = "", share = false, error = ""))
        // A later failure leaves the switch usable with the value last heard.
        assertNull(mixesWhy(usable = true, reason = "", share = true, error = "refused"))
    }

    @Test
    fun tryAgainIsOfferedOnlyWhileTheSwitchIsUnread() {
        assertTrue(mixesCanRetry(usable = true, reason = "", share = null, error = "refused"))
        assertFalse(mixesCanRetry(usable = false, reason = "", share = null, error = "refused"))
        assertFalse(mixesCanRetry(usable = true, reason = "old", share = null, error = "refused"))
        assertFalse(mixesCanRetry(usable = true, reason = "", share = true, error = "refused"))
        assertFalse(mixesCanRetry(usable = true, reason = "", share = null, error = ""))
    }

    @Test
    fun anAnswerBelongsToOneLogin() {
        assertEquals("ann@https://music.example.com", loginKey("ann", " https://music.example.com/ "))
        assertFalse(loginKey("ann", "https://a") == loginKey("bob", "https://a"))
    }

    @Test
    fun theLineSaysWhatTheLastRunCameTo() {
        // A failed run is said even though the switch stays usable.
        assertEquals("{0}", mixesLine(share = true, error = "refused", making = false, empty = false))
        assertEquals("Making today's playlist…", mixesLine(share = true, error = "", making = true, empty = false))
        assertEquals("There is nothing to make today's playlist from yet.", mixesLine(share = true, error = "", making = false, empty = true))
        val does = "Sends your favourites and play counts to the Activity service. Others only see the songs a mix picks."
        assertEquals(does, mixesLine(share = true, error = "", making = false, empty = false))
        assertEquals(does, mixesLine(share = false, error = "", making = false, empty = true))
    }

    @Test
    fun theSwitchSaysWhenTodaysListWaitsForWifi() {
        assertEquals("Waiting for Wi-Fi to make today's playlist.", mixesNote(share = true, waiting = true, mayDownload = false))
        // Today's list is there already.
        assertNull(mixesNote(share = true, waiting = false, mayDownload = false))
        // On Wi-Fi now, or waiting for something else.
        assertNull(mixesNote(share = true, waiting = true, mayDownload = true))
        assertNull(mixesNote(share = false, waiting = true, mayDownload = false))
        assertNull(mixesNote(share = null, waiting = true, mayDownload = false))
    }

    @Test
    fun aRunIsDueAgainAfterAChangeOrSomeTimeAfterAFailure() {
        val ran = MixDue("2026-12-09", 1, true)
        assertTrue(mixesDue(null, ran, null, 0))
        assertFalse(mixesDue(ran, ran, null, 1_000_000))
        assertTrue(mixesDue(ran, ran.copy(date = "2026-12-10"), null, 0))
        assertTrue(mixesDue(ran, ran.copy(sync = 2), null, 0))
        assertTrue(mixesDue(ran, ran.copy(mayRead = false), null, 0))
        assertFalse(mixesDue(ran, ran, retryAt = 900_000, nowMs = 899_999))
        assertTrue(mixesDue(ran, ran, retryAt = 900_000, nowMs = 900_000))
    }
}
