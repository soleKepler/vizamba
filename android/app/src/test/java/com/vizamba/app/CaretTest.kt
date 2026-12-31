package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Test

class CaretTest {
    @Test
    fun anArrowPointsTheWayTheLanguageIsRead() {
        assertEquals(Ph.CARET_RIGHT, caret(end = true, rtl = false))
        assertEquals(Ph.CARET_LEFT, caret(end = false, rtl = false))
        assertEquals(Ph.CARET_LEFT, caret(end = true, rtl = true))
        assertEquals(Ph.CARET_RIGHT, caret(end = false, rtl = true))
    }
}
