package com.vizamba.app

import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The service may spell the user's name in another case than it was typed: both are this user. */
class OwnNameTest {
    @After fun forget() {
        Activity.me.value = ""
        Activity.stored.value = null
        Activity.party.value = null
    }

    @Test fun eitherSpellingIsMe() {
        Activity.me.value = "ann"
        assertTrue(Activity.isMe("ann"))
        assertFalse(Activity.isMe("Ann"))
        Activity.stored.value = "Ann"
        assertTrue(Activity.isMe("Ann"))
        assertTrue(Activity.isMe("ann"))
        assertFalse(Activity.isMe("bob"))
        assertFalse(Activity.isMe(null))
    }

    @Test fun thePartyIsAskedInItsOwnSpelling() {
        Activity.me.value = "ann"
        Activity.stored.value = "Ann"
        assertEquals("ann", Activity.partyMe())
        Activity.party.value = Party(1, "Ann", listOf("Ann", "bob"))
        assertEquals("Ann", Activity.partyMe())
        assertNull("a DJ follows nobody", Activity.followingDj())
    }
}
