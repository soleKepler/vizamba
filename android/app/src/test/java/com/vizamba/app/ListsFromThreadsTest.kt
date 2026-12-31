package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Test
import kotlin.concurrent.thread

/** Lists that several threads fill, and lists a server sends: a page that is given one entry twice ends the app (its keys). */
class ListsFromThreadsTest {
    @Test
    fun favouritesReadTwiceAtOnceAreListedOnce() {
        val ids = List(200) { "s$it" }
        repeat(300) {
            List(4) { thread { Favourites.take(ids) } }.forEach { it.join() }
            assertEquals(ids.size, Favourites.count())
        }
    }

    @Test
    fun aStationSentTwiceIsListedOnce() {
        val one = Station("r1", "A", "https://a.example/s")
        assertEquals(listOf(one), eachOnce(listOf(one, one.copy(name = "A again"))))
    }
}
