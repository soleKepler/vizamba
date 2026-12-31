package com.vizamba.app

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** When Android keeps closing a chosen output (it will not play there), Vizamba stops asking for it. */
class LossGuardTest {
    @Test
    fun an_output_closed_again_and_again_is_given_up() {
        val guard = LossGuard()
        assertFalse(guard.lost(1_000))
        assertFalse(guard.lost(1_600))
        assertFalse(guard.lost(2_200))
        assertTrue(guard.lost(2_800))
    }

    @Test
    fun losses_far_apart_never_give_it_up() {
        val guard = LossGuard()
        for (i in 1..20) assertFalse(guard.lost(i * 10_000L))
    }

    @Test
    fun a_new_choice_starts_the_count_again() {
        val guard = LossGuard()
        repeat(3) { guard.lost(1_000L + it) }
        guard.reset()
        assertFalse(guard.lost(1_100))
    }
}
