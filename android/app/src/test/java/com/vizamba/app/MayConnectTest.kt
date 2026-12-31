package com.vizamba.app

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Who may connect to the player: what it hands out carries the server login. */
class MayConnectTest {
    private val own = "com.vizamba.app"

    @Test fun anotherAppIsTurnedAway() {
        assertFalse(mayConnect("com.example.other", own, trusted = false, car = false))
        // A name that only looks like this app's.
        assertFalse(mayConnect("$own.evil", own, trusted = false, car = false))
    }

    @Test fun thisAppTheSystemAndTheCarAreLetIn() {
        assertTrue(mayConnect(own, own, trusted = false, car = false))
        assertTrue(mayConnect("com.android.systemui", own, trusted = true, car = false))
        assertTrue(mayConnect("com.google.android.projection.gearhead", own, trusted = false, car = true))
    }
}
