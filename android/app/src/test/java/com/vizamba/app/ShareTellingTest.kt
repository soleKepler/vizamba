package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The Online activity switch and the service: off wins. The computer's rules (`ShareTelling` in the shared Rust). */
class ShareTellingTest {
    @Test
    fun a_sign_in_tells_an_off_and_never_an_on() {
        val telling = ShareTelling()
        telling.signedIn(true)
        assertNull(telling.next())
        telling.signedIn(false)
        assertEquals(false, telling.next()?.on)
    }

    @Test
    fun an_off_is_kept_until_it_arrives() {
        val telling = ShareTelling()
        telling.switched(false)
        assertTrue(telling.answered(telling.next()!!, arrived = false))
        val again = telling.next()!!
        assertFalse(again.on)
        assertTrue(telling.answered(again, arrived = true))
        assertNull(telling.next())
    }

    @Test
    fun an_on_that_did_not_arrive_is_not_sent_again_later() {
        val telling = ShareTelling()
        telling.switched(true)
        assertTrue(telling.answered(telling.next()!!, arrived = false))
        assertNull(telling.next())
    }

    @Test
    fun an_answer_settles_only_what_it_was_about() {
        val telling = ShareTelling()
        telling.switched(true)
        val on = telling.next()!!
        telling.switched(false)
        telling.answered(on, arrived = true)
        val off = telling.next()!!
        assertFalse(off.on)
        telling.signedIn(false)
        assertFalse(telling.answered(off, arrived = true))
        assertEquals(false, telling.next()?.on)
    }
}
