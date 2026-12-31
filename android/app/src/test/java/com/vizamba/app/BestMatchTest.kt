package com.vizamba.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class BestMatchTest {
    private val amber = Song("s1", "Amber", "Velvet Hour", "Tin Roof", null, "c1", 200)
    private val fields = Album("b1", "Amber Fields", "Ines Calder", null, null, null)
    private val beyonce = Artist("a1", "Beyoncé", 3, null)
    private fun found(artists: List<Artist> = emptyList(), albums: List<Album> = emptyList(), songs: List<Song> = emptyList()) = SearchResults(artists, albums, songs)

    @Test fun anArtistGoesBeforeAnAlbumAndAnAlbumBeforeASong() {
        assertEquals(Best.OfAlbum(fields), bestMatch("amber", found(albums = listOf(fields), songs = listOf(amber))))
        val band = Artist("a2", "Amber Run", 1, null)
        assertEquals(Best.OfArtist(band), bestMatch("Amber", found(listOf(band), listOf(fields), listOf(amber))))
        assertEquals(Best.OfSong(amber), bestMatch("am", found(songs = listOf(amber))))
    }

    @Test fun accentsAndCapitalsDoNotCount() = assertEquals(Best.OfArtist(beyonce), bestMatch(" BEYONCE", found(listOf(beyonce))))

    @Test fun theExactNameGoesBeforeALongerOne() {
        val exact = fields.copy(id = "b2", name = "Amber")
        assertEquals(Best.OfAlbum(exact), bestMatch("amber", found(albums = listOf(fields, exact))))
    }

    @Test fun aNameThatOnlyHoldsTheWordIsNotIt() {
        assertNull(bestMatch("fields", found(albums = listOf(fields))))
        assertNull(bestMatch("  ", found(albums = listOf(fields))))
    }

    @Test fun aBestSongIsNotListedAgain() {
        val other = amber.copy(id = "s2")
        assertEquals(listOf(other), songsUnder(Best.OfSong(amber), listOf(amber, other)))
        assertEquals(listOf(amber, other), songsUnder(Best.OfAlbum(fields), listOf(amber, other)))
    }

    @Test fun whatWasFoundGoesFirstOnceAndEightAreKept() {
        val old = (1..8).map { Recent("n$it", ItemKind.Album, "b$it") }
        val list = withRecent(old, Recent("again", ItemKind.Album, "b3"))
        assertEquals(8, list.size)
        assertEquals("again", list.first().name)
        assertEquals(1, list.count { it.id == "b3" })
        assertEquals("b7", withRecent(old, Recent("new", ItemKind.Song, "b1")).last().id)
    }

    @Test fun whatWasTypedBeforeIsStillReadAndTheRestComesBackWhole() {
        val album = Recent("Amber \"Fields\"", ItemKind.Album, "b1", "Ines Calder", "c2")
        assertEquals(album, Recent.read(album.write()))
        assertEquals(Recent("old words"), Recent.read("old words"))
        assertNull(Recent.read("  "))
    }

    @Test fun listeningLeavesYourPartyOut() {
        val all = listOf("Deniz", "Sofia", "Emil").map { Listener(it, "s", "Undertow", "Hollow Tides", true, 60_000, 180_000, 1_000) }
        assertEquals(listOf("Sofia", "Emil"), listeningShown(all, listOf("Deniz", "Me")).map { it.user })
        assertEquals(all, listeningShown(all, emptyList()))
    }

    @Test fun aSongMovesOnWhileItPlaysAndStopsAtItsEnd() {
        val l = Listener("Sofia", "s", "Undertow", "Hollow Tides", true, 60_000, 180_000, 1_000)
        assertEquals(90_000L, l.place(31_000))
        assertEquals(180_000L, l.place(900_000))
        assertEquals(60_000L, l.copy(playing = false).place(31_000))
        assertEquals(60_000L, l.place(0))
        assertNull(l.copy(durationMs = 0).share(31_000))
    }
}
