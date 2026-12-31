package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ResumeTest {
    @Test
    fun theSameLoginKeepsTheWholeQueueAndItsPlace() {
        val p = placeKept(listOf("srv:1", "srv:2"), listOf(1, 0), 1, 5_000, serverToo = true)!!
        assertEquals(Place(listOf(0, 1), listOf(1, 0), 1, 5_000), p)
    }

    @Test
    fun anotherLoginKeepsOnlyThePhonesSongs() {
        val p = placeKept(listOf("srv:1", "local:s:a", "srv:2", "local:s:b"), listOf(0, 1, 2, 3), 3, 5_000, serverToo = false)!!
        assertEquals(Place(listOf(1, 3), listOf(0, 1), 1, 5_000), p)
    }

    @Test
    fun whenTheSongItWasOnIsGoneTheNextOneStartsAtItsBeginning() {
        val p = placeKept(listOf("local:s:a", "srv:1", "local:s:b"), listOf(0, 1, 2), 1, 5_000, serverToo = false)!!
        assertEquals(Place(listOf(0, 2), listOf(0, 1), 1, 0), p)
    }

    @Test
    fun nothingLeftIsNothing() {
        assertNull(placeKept(listOf("srv:1"), listOf(0), 0, 5_000, serverToo = false))
        assertNull(placeKept(emptyList(), emptyList(), 0, 0, serverToo = true))
    }

    @Test
    fun aDamagedOrderFallsBackToTheQueuesOwn() {
        val p = placeKept(listOf("srv:1", "srv:2"), listOf(0, 0, 7), 9, 5_000, serverToo = true)!!
        assertEquals(Place(listOf(0, 1), listOf(0, 1), 1, 0), p)
    }

    @Test
    fun everyPageIsReadBackAsItWas() {
        val pages = listOf(Page.Home, Page.LibraryTab(4), Page.Search, Page.Profile, Page.Settings, Page.Equalizer, Page.Favourites, Page.Party, Page.UserPage("a b:c"), Page.People("", true), Page.People("bob", false), Page.AlbumPage("al-1:x"), Page.ArtistPage("local:a:2"), Page.PlaylistPage("local:p:3"))
        assertEquals(pages, pages.map { pageNamed(pageName(it)) })
    }

    @Test
    fun anUnknownPageIsLeftOut() {
        assertNull(pageNamed("NoSuchPage"))
        assertNull(pageNamed("AlbumPage"))
    }
}
