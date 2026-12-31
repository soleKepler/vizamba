package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class CollectionHeadTest {
    @Test
    fun drawsTogetherEvenlyOverItsRoom() {
        assertEquals(0f, headShrink(0f, 84f), 0f)
        assertEquals(0.5f, headShrink(42f, 84f), 0.001f)
        assertEquals(1f, headShrink(84f, 84f), 0f)
        assertEquals(1f, headShrink(5000f, 84f), 0f)
        assertTrue((1..84).all { headShrink(it.toFloat(), 84f) > headShrink(it - 1f, 84f) })
        // A card that is as small as it gets has no way to go: whole at the top, small past it.
        assertEquals(0f, headShrink(0f, 0f), 0f)
        assertEquals(1f, headShrink(1f, 0f), 0f)
    }

    @Test
    fun restsAtOneOfItsTwoLooks() {
        assertNull(headRest(0, 0, 84, whole = false))
        assertNull(headRest(84, 0, 84, whole = false))
        assertEquals(0, headRest(30, 0, 84, whole = false))
        assertEquals(84, headRest(60, 0, 84, whole = false))
        // An artist's picture may stand anywhere until the words begin to change.
        assertNull(headRest(150, 204, 292, whole = false))
        assertEquals(204, headRest(220, 204, 292, whole = false))
        // A list that cannot go on has no small look to reach.
        assertEquals(0, headRest(60, 0, 84, whole = true))
    }
}
