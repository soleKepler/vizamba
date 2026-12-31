package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class WaitingWordsTest {
    @Test
    fun a_list_the_service_has_not_answered_for_is_not_called_empty() {
        assertEquals("Looking…", waitingWords(heard = false, failed = false))
        assertEquals("The Activity service cannot be reached.", waitingWords(heard = false, failed = true))
        // Once it has answered, what it said stands, also while a later ask fails.
        assertNull(waitingWords(heard = true, failed = false))
        assertNull(waitingWords(heard = true, failed = true))
    }
}
