package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The queue a party listener gets back when the party ends. */
class OwnQueueTest {
    private val own = OwnQueue<String>()

    @Test fun theFirstOneIsKept() {
        own.keep(listOf("mine"), 0, 7)
        own.keep(listOf("dj"), 0, 0)
        own.becameDj()
        assertEquals(OwnQueue.Kept(listOf("mine"), 0, 7), own.take())
        assertNull("and put back once", own.take())
    }

    @Test fun whoJoinedWithNothingGetsNothing() {
        own.keep(emptyList(), 0, 0)
        // The DJ's first song is in the player by now.
        own.keep(listOf("dj"), 0, 0)
        assertNull(own.take())
    }

    @Test fun whatIsPlayedAsDjIsTheirsAfterwards() {
        own.keep(emptyList(), 0, 0)
        own.becameDj()
        own.keep(listOf("as dj"), 0, 0)
        assertEquals(listOf("as dj"), own.take()?.items)
    }
}
