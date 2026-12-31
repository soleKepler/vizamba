package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SelectionTest {
    private fun song(id: String) = ItemRef(ItemKind.Song, id, "Song $id")
    private fun album(id: String) = ItemRef(ItemKind.Album, id, "Album $id")
    private fun playlist(id: String, mix: Boolean = false) = ItemRef(ItemKind.Playlist, id, "List $id", mix = mix)

    @Test fun pickingBeginsAndLettingGoOfTheLastEnds() {
        var s = SelectionState()
        assertFalse(s.active)
        s = s.toggle(song("a"))
        assertTrue(s.active && s.has(song("a")) && s.count == 1)
        s = s.toggle(song("b"))
        assertEquals(2, s.count)
        s = s.toggle(song("a")).toggle(song("b"))
        assertFalse("it ends by itself when nothing is picked", s.active)
    }

    @Test fun oneKindAtATime() {
        val s = SelectionState().begin(song("a")).toggle(album("x"))
        assertEquals(listOf("a"), s.items.map { it.id })
    }

    @Test fun selectAllNeedsAListThatIsWhollyKnown() {
        val none = SelectionState().begin(song("a"))
        assertFalse(none.canSelectAll)
        val pool = listOf(song("a"), song("b"), song("c"), album("z"))
        val s = SelectionState().begin(song("a"), pool)
        assertTrue(s.canSelectAll)
        assertEquals("only its own kind is in the pool", 3, s.pool.size)
        val all = s.selectAll()
        assertEquals(listOf("a", "b", "c"), all.items.map { it.id })
        assertTrue(all.allSelected)
        assertFalse("selecting all again lets go of everything", all.selectAll().active)
    }

    @Test fun songsOfThePhoneOffloadNothingToTheServer() {
        val mine = listOf(song("local:1"), song("local-2"))
        val a = selectionActions(mine, following = false)
        assertTrue(a.play && a.queue && a.playlist && a.favourite)
        assertFalse("nothing holds a file of this phone but the phone", a.keep)
        val theirs = selectionActions(listOf(song("s1"), song("s2")), following = false)
        assertTrue(theirs.keep && theirs.favourite)
        assertFalse("a playlist of the phone holds only its own files", theirs.playlist)
        val mixed = selectionActions(listOf(song("s1"), song("local:2")), following = false)
        assertTrue(mixed.keep && !mixed.playlist)
    }

    @Test fun onlyPlaylistsAreDeletedAndNotTheMixThatRenews() {
        assertTrue(selectionActions(listOf(playlist("p1"), playlist("p2")), false).delete)
        assertFalse(selectionActions(listOf(playlist("p1"), playlist("m", mix = true)), false).delete)
        assertFalse(selectionActions(listOf(album("a")), false).delete)
        assertFalse(selectionActions(listOf(song("s")), false).delete)
        assertFalse(selectionActions(listOf(album("a")), false).favourite)
    }

    @Test fun aPartyMemberCannotChangeThePlayer() {
        val a = selectionActions(listOf(song("s")), following = true)
        assertFalse(a.play || a.queue)
        assertTrue(a.favourite && a.keep)
        assertEquals(SelectionActions(), selectionActions(emptyList(), false))
    }

    @Test fun keepingLetsGoOnlyWhenEverythingIsKept() {
        val items = listOf(album("a"), album("b"), album("local:c"))
        assertFalse(keepMeansLetGo(items) { it == "album:a" })
        assertTrue(keepMeansLetGo(items) { it == "album:a" || it == "album:b" })
        assertFalse(keepMeansLetGo(listOf(album("local:c"))) { true })
    }
}
