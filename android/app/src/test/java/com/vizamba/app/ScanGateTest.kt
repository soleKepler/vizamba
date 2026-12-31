package com.vizamba.app

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ScanGateTest {
    @Test
    fun onlyTheFirstCodeIsTaken() {
        val gate = ScanGate()
        assertTrue(gate.take())
        // The camera goes on reading the same code until the scanner is gone.
        assertFalse(gate.take())
        assertFalse(gate.take())
    }
}
