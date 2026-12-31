package com.vizamba.app

import org.junit.After
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** A follower's phone that paused by itself stays paused under the older following (no shared party state). */
class PartyHeldTest {
    @Before fun following() {
        Activity.me.value = "me"
        Activity.party.value = Party(1, "dj", listOf("dj", "me"))
        PartyFollow.active = false
    }

    @After fun alone() {
        Activity.party.value = null
        Activity.me.value = ""
        PartyFollow.held.value = false
    }

    @Test fun aPauseByThePhoneIsKeptUntilPlayIsPressed() {
        PartyFollow.heldByPhone(true)
        assertTrue(PartyFollow.held.value)
        assertTrue("Play lets it join again", PartyFollow.rejoin())
        assertFalse(PartyFollow.held.value)
        assertFalse("and only once", PartyFollow.rejoin())
    }

    @Test fun thePhonesOwnReturnEndsIt() {
        PartyFollow.heldByPhone(true)
        PartyFollow.heldByPhone(false)
        assertFalse(PartyFollow.held.value)
    }

    @Test fun playIsOpenToAPhoneThatPausedItself() {
        assertTrue("the DJ's alone under the older following", playLocked(following = true, shared = false, held = false))
        assertFalse(playLocked(following = true, shared = false, held = true))
        assertFalse(playLocked(following = true, shared = true, held = false))
        assertFalse(playLocked(following = false, shared = false, held = false))
    }

    @Test fun aDjIsNeverHeld() {
        Activity.party.value = Party(1, "me", listOf("me", "dj"))
        PartyFollow.heldByPhone(true)
        assertFalse(PartyFollow.held.value)
    }
}
